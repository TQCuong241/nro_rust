//! 2-layer 3D orbiting anime Spirit Dragon effect for full Set Kích Hoạt (SKH) gear.
//! Uses three embedded hand-drawn cel-shaded RGBA sprites (head, scaled body+tail, clawed leg),
//! dynamically recolored per Activation Set (21 distinct themes, including Beerus Red-Gold-Purple)
//! and cached on GPU for locked 60 FPS rendering with front/back depth sorting around the actor.

use macroquad::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

const HEAD_PNG: &[u8] = include_bytes!("../assets/skh_dragon/head.png");
const BODY_PNG: &[u8] = include_bytes!("../assets/skh_dragon/body.png");
const LEG_PNG: &[u8] = include_bytes!("../assets/skh_dragon/leg.png");

const SEGMENTS: usize = 38;
/// +30% larger sleek anime dragon (0.76 * 1.30 ≈ 0.99).
const SIZE_MUL: f32 = 0.99;
/// 9.22 rad/s (~1.47 tight revolutions/sec).
const ORBIT_SPEED: f32 = 9.22;
/// ~324 deg tight wrap hugging the character closely.
const ARC_SPAN: f32 = 5.65;
const ORBIT_RX: f32 = 21.8;
const ORBIT_RY: f32 = 6.0;
const MID_Y_OFFSET: f32 = 34.0;
/// 0.28 vertical freq -> 3.5 tight horizontal turns per full 1..130 up/down cycle.
const VERTICAL_FREQ: f32 = 0.28;
const VERTICAL_AMP: f32 = 24.5;

/// 3-stop cel-shaded palette for recoloring the anime dragon per Activation Set:
/// - `low`: dorsal spine fins, horns & deep scale shadows
/// - `mid`: primary scales, body fire & mane
/// - `high`: bright scale highlights & belly plates
/// - `ink`: subtle deep outline tint
/// - `glow` / `accent`: spiritual Ki ribbon, tail fire & 4-point sparkles
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) struct DragonPalette {
    pub low: [u8; 3],
    pub mid: [u8; 3],
    pub high: [u8; 3],
    pub ink: [u8; 3],
    pub glow: [u8; 3],
    pub accent: [u8; 3],
    pub wave: bool,
}

impl DragonPalette {
    const fn new(
        low: [u8; 3],
        mid: [u8; 3],
        high: [u8; 3],
        ink: [u8; 3],
        glow: [u8; 3],
        accent: [u8; 3],
        wave: bool,
    ) -> Self {
        Self {
            low,
            mid,
            high,
            ink,
            glow,
            accent,
            wave,
        }
    }

    /// Maps any Activation Set option ID to its unique dragon color palette.
    pub(crate) const fn for_activation_option(option_id: u16) -> Self {
        match option_id {
            // 1. Songoku (129, 141) — Cam - Vàng Lửa
            129 | 141 => Self::new(
                [184, 52, 8],
                [244, 128, 22],
                [255, 236, 134],
                [56, 18, 6],
                [255, 168, 36],
                [255, 246, 188],
                false,
            ),
            // 2. Thiên Xin Hăng (127, 139) — Vàng Nắng Chói
            127 | 139 => Self::new(
                [168, 112, 8],
                [242, 194, 24],
                [255, 250, 188],
                [54, 34, 6],
                [255, 214, 48],
                [255, 254, 216],
                false,
            ),
            // 3. Kirin (128, 140) — Xanh Ngọc Băng
            128 | 140 => Self::new(
                [8, 108, 146],
                [24, 186, 232],
                [192, 250, 255],
                [6, 36, 52],
                [48, 216, 255],
                [222, 254, 255],
                false,
            ),
            // 4. Picolo (130, 142) — Ngọc Lục Bảo
            130 | 142 => Self::new(
                [14, 102, 44],
                [36, 184, 86],
                [176, 252, 184],
                [8, 42, 20],
                [58, 218, 112],
                [214, 255, 220],
                false,
            ),
            // 5. Ốc Tiêu (131, 143) — Xanh Bạc Hà
            131 | 143 => Self::new(
                [10, 104, 96],
                [26, 188, 168],
                [184, 255, 244],
                [6, 40, 38],
                [46, 226, 204],
                [218, 255, 250],
                false,
            ),
            // 6. Pikkoro Daimao (132, 144) — Xanh Ma Quỷ
            132 | 144 => Self::new(
                [46, 92, 14],
                [114, 176, 28],
                [222, 255, 142],
                [22, 42, 8],
                [146, 224, 48],
                [238, 255, 184],
                false,
            ),
            // 7. Kakarot (133, 136) — Xanh SSJ Blue
            133 | 136 => Self::new(
                [14, 56, 168],
                [34, 144, 248],
                [188, 244, 255],
                [8, 24, 64],
                [56, 188, 255],
                [220, 248, 255],
                false,
            ),
            // 8. Cadic / Vegeta (134, 137) — Xanh Chàm Hoàng Gia
            134 | 137 => Self::new(
                [48, 26, 154],
                [96, 68, 236],
                [206, 196, 255],
                [20, 12, 62],
                [132, 104, 255],
                [230, 224, 255],
                false,
            ),
            // 9. Nappa (135, 138) — Đồng Lửa Chiến Binh
            135 | 138 => Self::new(
                [122, 58, 18],
                [206, 118, 44],
                [255, 222, 166],
                [46, 22, 8],
                [236, 148, 66],
                [255, 236, 202],
                false,
            ),
            // 10. Yamcha / Kaioken (250, 253) — Đỏ Huyết - Cam
            250 | 253 => Self::new(
                [136, 10, 24],
                [234, 34, 46],
                [255, 178, 122],
                [52, 6, 14],
                [255, 56, 56],
                [255, 224, 196],
                false,
            ),
            // 11. Slug (251, 254) — Xanh Vực Thẳm
            251 | 254 => Self::new(
                [12, 84, 82],
                [28, 154, 142],
                [170, 248, 234],
                [8, 36, 36],
                [46, 198, 182],
                [206, 252, 242],
                false,
            ),
            // 12. Broly (252, 255) — Xanh Lục Huyền Thoại
            252 | 255 => Self::new(
                [22, 118, 18],
                [92, 218, 32],
                [228, 255, 138],
                [12, 46, 10],
                [132, 248, 58],
                [240, 255, 198],
                false,
            ),
            // 13. Nail (237..=240) — Xanh Băng Giá
            237..=240 => Self::new(
                [22, 92, 158],
                [66, 176, 242],
                [214, 248, 255],
                [12, 36, 62],
                [92, 202, 255],
                [236, 252, 255],
                false,
            ),
            // 14. Cadic M / Majin (241..=244) — Hồng Tím Majin
            241..=244 => Self::new(
                [118, 14, 112],
                [232, 46, 178],
                [255, 196, 242],
                [48, 8, 46],
                [248, 92, 214],
                [255, 226, 248],
                false,
            ),
            // 15. Thần Vũ Trụ Kaio (245..=248) — Xanh Sao - Vàng Kim
            245..=248 => Self::new(
                [18, 66, 162],
                [54, 142, 238],
                [255, 224, 106],
                [12, 28, 66],
                [86, 178, 255],
                [255, 232, 138],
                true,
            ),
            // 16. Gôhan (233, 234) — Vàng Kim Mặt Trời
            233 | 234 => Self::new(
                [158, 104, 10],
                [246, 192, 26],
                [255, 248, 176],
                [54, 34, 6],
                [255, 208, 44],
                [255, 252, 212],
                false,
            ),
            // 17. Goten (263, 264) — Hồng Anh Đào
            263 | 264 => Self::new(
                [154, 34, 76],
                [242, 92, 142],
                [255, 214, 228],
                [56, 14, 30],
                [255, 126, 168],
                [255, 236, 242],
                false,
            ),
            // 18. Frieza (265, 266) — Tím Hoàng Gia - Bạch Kim
            265 | 266 => Self::new(
                [86, 28, 146],
                [164, 86, 226],
                [244, 238, 255],
                [36, 14, 58],
                [184, 120, 248],
                [248, 244, 255],
                false,
            ),
            // 19. Cumber (267, 268) — Đỏ Máu - Đen Tím
            267 | 268 => Self::new(
                [68, 8, 24],
                [192, 18, 36],
                [255, 128, 96],
                [28, 4, 10],
                [232, 34, 52],
                [255, 186, 142],
                false,
            ),
            // 20. Thần Hủy Diệt Champa (269..=272) — Tím Hồng - Vàng
            269..=272 => Self::new(
                [104, 20, 142],
                [198, 52, 218],
                [255, 222, 114],
                [44, 10, 58],
                [224, 106, 255],
                [255, 226, 142],
                true,
            ),
            // 21. Thần Hủy Diệt Beerus (273..=276) — Đỏ - Vàng - Tím Hủy Diệt!
            273..=276 => Self::new(
                [132, 26, 224], // Tím Hủy Diệt (vảy lưng, sừng, bóng sâu)
                [236, 30, 56],  // Đỏ Lửa Crimson (thân vảy, bờm lửa, đuôi)
                [255, 220, 88], // Vàng Kim Thần (ánh vảy sáng, bụng rồng)
                [42, 8, 56],
                [224, 58, 170],
                [255, 224, 108],
                true,
            ),
            // Fallback: Classic Golden Dragon
            _ => Self::new(
                [184, 78, 12],
                [244, 152, 26],
                [255, 238, 142],
                [56, 24, 6],
                [255, 196, 56],
                [255, 248, 198],
                false,
            ),
        }
    }
}

fn lerp_rgb_u8(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (f32::from(a[0]) + (f32::from(b[0]) - f32::from(a[0])) * t).round() as u8,
        (f32::from(a[1]) + (f32::from(b[1]) - f32::from(a[1])) * t).round() as u8,
        (f32::from(a[2]) + (f32::from(b[2]) - f32::from(a[2])) * t).round() as u8,
    ]
}

fn recolor_dragon_image(png_bytes: &[u8], pal: DragonPalette) -> Image {
    let mut image = Image::from_file_with_format(png_bytes, Some(ImageFormat::Png))
        .expect("embedded skh dragon png");
    let w = image.width as usize;
    let pixels = image.get_image_data_mut();
    for (idx, px) in pixels.iter_mut().enumerate() {
        let [r, g, b, a] = *px;
        if a < 8 {
            continue;
        }
        // Keep glowing cyan-white eyes & crisp white fangs/claws untouched!
        if b > 175 && r > 155 && g > 175 {
            continue;
        }
        let rn = f32::from(r) / 255.0;
        let gn = f32::from(g) / 255.0;
        let bn = f32::from(b) / 255.0;
        let mx = rn.max(gn).max(bn);
        let mn = rn.min(gn).min(bn);
        let l = (mx + mn) * 0.5;
        let sat = if (mx - mn).abs() < 1e-5 {
            0.0
        } else if l > 0.5 {
            (mx - mn) / (2.0 - mx - mn)
        } else {
            (mx - mn) / (mx + mn)
        };

        // Dark ink outlines -> crisp themed obsidian
        if l < 0.21 {
            px[0] = (f32::from(r) * 0.45 + f32::from(pal.ink[0]) * 0.55).round() as u8;
            px[1] = (f32::from(g) * 0.45 + f32::from(pal.ink[1]) * 0.55).round() as u8;
            px[2] = (f32::from(b) * 0.45 + f32::from(pal.ink[2]) * 0.55).round() as u8;
            continue;
        }
        if sat < 0.14 {
            continue;
        }

        let wave = if pal.wave && w > 0 {
            let x = (idx % w) as f32;
            let y = (idx / w) as f32;
            0.055 * ((x / w as f32) * 11.0 + y * 0.04).sin()
        } else {
            0.0
        };
        let t = (l + wave).clamp(0.20, 0.95);
        let rgb = if t >= 0.67 {
            let u = ((t - 0.67) / 0.24).clamp(0.0, 1.0);
            lerp_rgb_u8(pal.high, [255, 250, 224], u * 0.48)
        } else if t >= 0.47 {
            lerp_rgb_u8(pal.mid, pal.high, (t - 0.47) / 0.20)
        } else {
            lerp_rgb_u8(pal.low, pal.mid, (t - 0.21) / 0.26)
        };
        px[0] = rgb[0];
        px[1] = rgb[1];
        px[2] = rgb[2];
    }
    image
}

struct DragonTextures {
    head: Texture2D,
    body: Texture2D,
    leg: Texture2D,
    head_aspect: f32,
    leg_aspect: f32,
}

impl DragonTextures {
    fn load(pal: DragonPalette) -> Self {
        let head = Texture2D::from_image(&recolor_dragon_image(HEAD_PNG, pal));
        let body = Texture2D::from_image(&recolor_dragon_image(BODY_PNG, pal));
        let leg = Texture2D::from_image(&recolor_dragon_image(LEG_PNG, pal));
        head.set_filter(FilterMode::Linear);
        body.set_filter(FilterMode::Linear);
        leg.set_filter(FilterMode::Linear);
        let head_aspect = (head.width() / head.height().max(1.0)).max(0.5);
        let leg_aspect = (leg.width() / leg.height().max(1.0)).max(0.5);
        Self {
            head,
            body,
            leg,
            head_aspect,
            leg_aspect,
        }
    }
}

thread_local! {
    static DRAGON_TEXTURES: RefCell<HashMap<DragonPalette, DragonTextures>> =
        RefCell::new(HashMap::new());
}

fn with_dragon_textures<F: FnOnce(&DragonTextures)>(pal: DragonPalette, f: F) {
    DRAGON_TEXTURES.with(|slot| {
        let mut map = slot.borrow_mut();
        let textures = map.entry(pal).or_insert_with(|| DragonTextures::load(pal));
        f(textures);
    });
}

#[derive(Clone, Copy)]
struct SpineSample {
    x: f32,
    y: f32,
    z: f32,
}

fn sample_spine(cx: f32, feet_y: f32, scale: f32, time: f32, seg: usize) -> SpineSample {
    let frac = seg as f32 / SEGMENTS as f32;
    let theta = -time * ORBIT_SPEED + frac * ARC_SPAN;
    let rx = ORBIT_RX * scale;
    let ry = ORBIT_RY * scale;
    let mid_y = feet_y - MID_Y_OFFSET * scale;
    let y_helix = (theta * VERTICAL_FREQ + 0.4).sin() * VERTICAL_AMP * scale;
    let slither = (seg as f32 * 0.45 - time * 15.5).sin() * 0.85 * scale * SIZE_MUL;
    SpineSample {
        x: cx + theta.cos() * rx,
        y: mid_y + y_helix + theta.sin() * ry + slither,
        z: theta.sin(),
    }
}

fn rgb_alpha(rgb: [u8; 3], alpha: f32) -> Color {
    Color::new(
        f32::from(rgb[0]) / 255.0,
        f32::from(rgb[1]) / 255.0,
        f32::from(rgb[2]) / 255.0,
        alpha.clamp(0.0, 1.0),
    )
}

fn draw_four_point_star(center: Vec2, radius: f32, color: Color) {
    if radius <= 0.3 || color.a <= 0.01 {
        return;
    }
    let inner = (radius * 0.25).max(0.4);
    let top = vec2(center.x, center.y - radius);
    let bottom = vec2(center.x, center.y + radius);
    let left = vec2(center.x - radius, center.y);
    let right = vec2(center.x + radius, center.y);
    let tl = vec2(center.x - inner, center.y - inner);
    let tr = vec2(center.x + inner, center.y - inner);
    let bl = vec2(center.x - inner, center.y + inner);
    let br = vec2(center.x + inner, center.y + inner);
    draw_triangle(top, tl, tr, color);
    draw_triangle(bottom, br, bl, color);
    draw_triangle(left, bl, tl, color);
    draw_triangle(right, tr, br, color);
}

#[allow(clippy::too_many_arguments)]
fn draw_pivoted_sprite(
    texture: &Texture2D,
    pos: Vec2,
    draw_w: f32,
    draw_h: f32,
    piv_u: f32,
    piv_v: f32,
    angle: f32,
    flip_y: bool,
    tint: Color,
) {
    let lx0 = -piv_u * draw_w;
    let lx1 = (1.0 - piv_u) * draw_w;
    let (ly0, ly1) = if flip_y {
        (piv_v * draw_h, -(1.0 - piv_v) * draw_h)
    } else {
        (-piv_v * draw_h, (1.0 - piv_v) * draw_h)
    };
    let (ca, sa) = (angle.cos(), angle.sin());
    let xform = |lx: f32, ly: f32| -> (f32, f32) {
        (pos.x + lx * ca - ly * sa, pos.y + lx * sa + ly * ca)
    };
    let (x00, y00) = xform(lx0, ly0);
    let (x10, y10) = xform(lx1, ly0);
    let (x11, y11) = xform(lx1, ly1);
    let (x01, y01) = xform(lx0, ly1);

    let vertices = vec![
        Vertex::new(x00, y00, 0.0, 0.0, 0.0, tint),
        Vertex::new(x10, y10, 0.0, 1.0, 0.0, tint),
        Vertex::new(x11, y11, 0.0, 1.0, 1.0, tint),
        Vertex::new(x01, y01, 0.0, 0.0, 1.0, tint),
    ];
    let indices = vec![0, 1, 2, 0, 2, 3];
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: Some(texture.clone()),
    });
}

#[derive(Clone, Copy)]
struct LegSpec {
    idx: usize,
    far: bool,
    mul: f32,
    phase: f32,
}

const LEG_SPECS: [LegSpec; 4] = [
    LegSpec { idx: 6,  far: true,  mul: 0.94, phase: 0.0 },
    LegSpec { idx: 21, far: true,  mul: 0.86, phase: 2.2 },
    LegSpec { idx: 6,  far: false, mul: 1.00, phase: 1.1 },
    LegSpec { idx: 21, far: false, mul: 0.90, phase: 3.3 },
];

/// Renders the back (`behind == true`) or front (`behind == false`) depth pass of the
/// 4-legged anime Spirit Dragon colored to match the active Activation Set (`option_id`).
pub(crate) fn draw_skh_spirit_dragon(feet: Vec2, scale: f32, behind: bool, option_id: u16) {
    if scale <= 0.05 {
        return;
    }
    let pal = DragonPalette::for_activation_option(option_id);
    let time = get_time() as f32;
    let mut pts = [SpineSample { x: 0.0, y: 0.0, z: 0.0 }; SEGMENTS + 1];
    for (s, slot) in pts.iter_mut().enumerate() {
        *slot = sample_spine(feet.x, feet.y, scale, time, s);
    }

    let mut top_v = [Vec2::ZERO; SEGMENTS + 1];
    let mut bot_v = [Vec2::ZERO; SEGMENTS + 1];
    let mut tangs = [Vec2::ZERO; SEGMENTS + 1];
    let mut ups = [Vec2::ZERO; SEGMENTS + 1];

    for s in 0..=SEGMENTS {
        let p_prev = pts[s.saturating_sub(1)];
        let p_next = pts[(s + 1).min(SEGMENTS)];
        let dx = p_prev.x - p_next.x;
        let dy = p_prev.y - p_next.y;
        let len = dx.hypot(dy).max(1e-3);
        let tx = dx / len;
        let ty = dy / len;
        tangs[s] = vec2(tx, ty);

        let sign_smooth = (tx * 2.4).tanh();
        let tilt = (ty * 0.55).clamp(-0.45, 0.45);
        let mut ux = tilt * sign_smooth;
        let mut uy = -1.0_f32;
        let ul = ux.hypot(uy);
        ux /= ul;
        uy /= ul;
        ups[s] = vec2(ux, uy);

        let persp = 0.88 + 0.16 * (0.5 * (pts[s].z + 1.0));
        let half_h = 4.4 * scale * SIZE_MUL * persp;
        top_v[s] = vec2(pts[s].x + ux * half_h, pts[s].y + uy * half_h);
        bot_v[s] = vec2(pts[s].x - ux * half_h, pts[s].y - uy * half_h);
    }

    with_dragon_textures(pal, |tex| {
        // 1. Subtle set-colored Ki energy streak along the tight dragon coil
        let glow_alpha = if behind { 0.15 } else { 0.24 };
        for s in (0..SEGMENTS).rev() {
            let mz = 0.5 * (pts[s].z + pts[s + 1].z);
            if (mz >= 0.0) == behind {
                continue;
            }
            let persp = 0.88 + 0.16 * (0.5 * (mz + 1.0));
            let u = 1.0 - s as f32 / SEGMENTS as f32;
            let fade_tail = (u * 3.2).min(1.0);
            draw_line(
                pts[s + 1].x,
                pts[s + 1].y,
                pts[s].x,
                pts[s].y,
                9.5 * scale * SIZE_MUL * persp,
                rgb_alpha(pal.glow, glow_alpha * fade_tail),
            );
        }

        let draw_legs = |far_side: bool| {
            for spec in LEG_SPECS {
                if spec.far != far_side {
                    continue;
                }
                let p = pts[spec.idx];
                if (p.z >= 0.0) != !behind {
                    continue;
                }
                let t = tangs[spec.idx];
                let u = ups[spec.idx];
                let ang = t.y.atan2(t.x);
                let flip_y = ang.cos() < 0.0;
                let persp = 0.88 + 0.16 * (0.5 * (p.z + 1.0));
                let swing = (time * 15.5 + spec.phase).sin() * 0.22;
                let off_fwd = if spec.far { 2.2 } else { 0.0 } * scale * SIZE_MUL * persp;
                let off_down = if spec.far { 1.3 } else { 0.6 } * scale * SIZE_MUL * persp;
                let pos = vec2(
                    p.x + t.x * off_fwd - u.x * off_down,
                    p.y + t.y * off_fwd - u.y * off_down,
                );
                let leg_h = 13.0 * scale * SIZE_MUL * persp * spec.mul;
                let leg_w = leg_h * tex.leg_aspect;
                let depth_shade = 0.86 + 0.14 * (0.5 * (p.z + 1.0));
                let shade = depth_shade * if spec.far { 0.78 } else { 1.0 };
                let alpha = if behind { 0.92 } else { 1.0 };
                let tint = Color::new(shade, shade, shade, alpha);
                draw_pivoted_sprite(
                    &tex.leg,
                    pos,
                    leg_w,
                    leg_h,
                    0.37,
                    0.14,
                    ang + if flip_y { -swing } else { swing },
                    flip_y,
                    tint,
                );
            }
        };

        // 2. Far-side dragon legs (tucked behind scaled torso)
        draw_legs(true);

        // 3. Textured curved dragon body + blazing flame tail in 1 single GPU Mesh draw call
        let mut vertices = Vec::with_capacity(SEGMENTS * 4);
        let mut indices = Vec::with_capacity(SEGMENTS * 6);
        let body_alpha = if behind { 0.92 } else { 1.0 };
        for s in (0..SEGMENTS).rev() {
            let mz = 0.5 * (pts[s].z + pts[s + 1].z);
            if (mz >= 0.0) == behind {
                continue;
            }
            let shade = 0.85 + 0.15 * (0.5 * (mz + 1.0));
            let col = Color::new(shade, shade, shade, body_alpha);
            let u0 = 1.0 - s as f32 / SEGMENTS as f32;
            let u1 = 1.0 - (s + 1) as f32 / SEGMENTS as f32;
            let base = vertices.len() as u16;
            vertices.push(Vertex::new(top_v[s].x, top_v[s].y, 0.0, u0, 0.0, col));
            vertices.push(Vertex::new(top_v[s + 1].x, top_v[s + 1].y, 0.0, u1, 0.0, col));
            vertices.push(Vertex::new(bot_v[s + 1].x, bot_v[s + 1].y, 0.0, u1, 1.0, col));
            vertices.push(Vertex::new(bot_v[s].x, bot_v[s].y, 0.0, u0, 1.0, col));
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        if !indices.is_empty() {
            draw_mesh(&Mesh {
                vertices,
                indices,
                texture: Some(tex.body.clone()),
            });
        }

        // 4. Near-side dragon legs (drawn seamlessly on top of scaled flank)
        draw_legs(false);

        // 5. Flickering set-themed tail fire aura
        let tail = pts[SEGMENTS];
        if (tail.z >= 0.0) == !behind {
            let fl = 0.72 + 0.28 * (time * 24.0).sin();
            draw_circle(
                tail.x,
                tail.y,
                6.2 * scale * SIZE_MUL,
                rgb_alpha(pal.glow, 0.30 * fl),
            );
            draw_circle(
                tail.x,
                tail.y,
                3.2 * scale * SIZE_MUL,
                rgb_alpha(pal.accent, 0.54 * fl),
            );
        }

        // 6. Floating 4-point Ki sparkles trailing the dragon
        for i in 0..7_usize {
            let idx = ((i * 5 + (time * 24.0) as usize) % (SEGMENTS - 1)) + 1;
            let p = pts[idx];
            if (p.z >= 0.0) != !behind {
                continue;
            }
            let drift = (time * 3.0 + i as f32 * 0.29).fract();
            let sx = p.x + (time * 8.0 + i as f32 * 2.1).sin() * 3.0 * scale;
            let sy = p.y - drift * 8.5 * scale;
            draw_four_point_star(
                vec2(sx, sy),
                (1.0 + (1.0 - drift) * 1.7) * scale,
                rgb_alpha(pal.accent, (1.0 - drift) * 0.90),
            );
        }

        // 7. Hand-drawn anime Dragon Head with breathing pulse & cyan eye glint
        let h_pt = pts[0];
        let n_pt = pts[1];
        if (h_pt.z >= 0.0) == !behind {
            let dx = h_pt.x - n_pt.x;
            let dy = h_pt.y - n_pt.y;
            let ang = dy.atan2(dx);
            let flip_y = ang.cos() < 0.0;
            let persp = 0.88 + 0.16 * (0.5 * (h_pt.z + 1.0));
            let breath = 1.0 + 0.03 * (time * 12.0).sin();
            let head_h = 18.8 * scale * SIZE_MUL * persp * breath;
            let head_w = head_h * tex.head_aspect;
            let shade = 0.86 + 0.14 * (0.5 * (h_pt.z + 1.0));
            let alpha = if behind { 0.94 } else { 1.0 };
            draw_pivoted_sprite(
                &tex.head,
                vec2(h_pt.x, h_pt.y),
                head_w,
                head_h,
                0.45,
                0.56,
                ang,
                flip_y,
                Color::new(shade, shade, shade, alpha),
            );

            // Subtle pulsing cyan-white glint on the dragon eye (u=0.67, v=0.49)
            let local_ex = (0.67 - 0.45) * head_w;
            let local_ey = (0.49 - 0.56) * head_h * if flip_y { -1.0 } else { 1.0 };
            let (ca, sa) = (ang.cos(), ang.sin());
            let eye_pos = vec2(
                h_pt.x + local_ex * ca - local_ey * sa,
                h_pt.y + local_ex * sa + local_ey * ca,
            );
            let eye_pulse = 0.5 + 0.5 * (time * 14.0).sin();
            draw_four_point_star(
                eye_pos,
                (1.25 + 1.05 * eye_pulse) * scale * SIZE_MUL,
                Color::new(0.84, 0.99, 1.0, 0.55 + 0.40 * eye_pulse),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_skh_dragon_pngs_recolor_cleanly_for_beerus_and_all_sets() {
        const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
        assert!(HEAD_PNG.starts_with(PNG_SIG));
        assert!(BODY_PNG.starts_with(PNG_SIG));
        assert!(LEG_PNG.starts_with(PNG_SIG));

        let beerus = DragonPalette::for_activation_option(273);
        assert_eq!(beerus, DragonPalette::for_activation_option(276));
        assert!(beerus.wave);
        // Beerus must be Purple (low), Crimson Red (mid), Divine Gold (high)
        assert!(beerus.low[2] > beerus.low[1]);
        assert!(beerus.mid[0] > 200 && beerus.mid[1] < 80);
        assert!(beerus.high[0] > 240 && beerus.high[1] > 200);

        // Verify distinct sets produce distinct palettes and recolor cleanly without panic
        assert_ne!(beerus, DragonPalette::for_activation_option(129));
        assert_ne!(beerus, DragonPalette::for_activation_option(250));
        assert_ne!(beerus, DragonPalette::for_activation_option(252));
        let img = recolor_dragon_image(HEAD_PNG, beerus);
        assert_eq!(img.width, 200);
        assert_eq!(img.height, 156);

        // Verify tight 1..130 envelope at 3.5 coils/cycle
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut max_dx = 0.0_f32;
        for step in 0..240 {
            let t = step as f32 * 0.025;
            let p = sample_spine(100.0, 200.0, 1.0, t, 0);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
            max_dx = max_dx.max((p.x - 100.0).abs());
        }
        assert!(max_dx <= 22.1 && max_dx >= 21.0, "max_dx={max_dx}");
        assert!(max_y >= 190.0 && max_y <= 200.0, "max_y={max_y}");
        assert!(min_y <= 140.0 && min_y >= 132.0, "min_y={min_y}");
    }
}
