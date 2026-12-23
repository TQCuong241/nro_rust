//! Four poses from the client's effectdata/17. All coordinates are logical world pixels.
use crate::{
    clock::Instant,
    state::{GameState, ShenronState},
};
use macroquad::prelude::*;

const BODY: &[u8] = include_bytes!("../assets/summon/dragon.png");
const FX: &[u8] = include_bytes!("../assets/summon/ritual.png");
const DEPART_SECONDS: f32 = 1.6;

pub(super) struct Art {
    body: Texture2D,
    fx: Texture2D,
    kind: u8,
}

impl Art {
    fn new(kind: u8) -> Self {
        let mut image = Image::from_file_with_format(
            if kind == 2 {
                include_bytes!("../assets/summon/ice.png")
            } else {
                BODY
            },
            Some(ImageFormat::Png),
        )
        .expect("summon body");
        if kind == 1 {
            // Recolour the scales only, retaining the golden plates, eyes and ink.
            for [r, g, b, _] in image.get_image_data_mut() {
                if *g > *r && *g > *b {
                    let v = *g;
                    *b = *r / 3;
                    *r = v.saturating_add(v / 2);
                    *g = v / 2 + v / 6;
                }
            }
        }
        let body = Texture2D::from_image(&image);
        let fx = Texture2D::from_file_with_format(
            if kind == 2 {
                include_bytes!("../assets/summon/ice-ritual.png")
            } else {
                FX
            },
            Some(ImageFormat::Png),
        );
        body.set_filter(FilterMode::Linear);
        fx.set_filter(FilterMode::Linear);
        Self { body, fx, kind }
    }
}

fn sprite(tex: &Texture2D, src: Rect, center: Vec2, size: Vec2, tint: Color) {
    let p = center - size * 0.5;
    draw_texture_ex(
        tex,
        p.x,
        p.y,
        tint,
        DrawTextureParams {
            source: Some(src),
            dest_size: Some(size),
            ..Default::default()
        },
    );
}

fn phase(s: &ShenronState, now: Instant) -> Option<(f32, f32, f32)> {
    let age = now.saturating_duration_since(s.started_at).as_secs_f32();
    let depart = s.departing_at.map_or(0., |start| {
        now.saturating_duration_since(start).as_secs_f32() / DEPART_SECONDS
    });
    (depart < 1.).then_some((age, (age / 0.85).min(1.) * (1. - depart), depart))
}

// The wire position is the summoner's feet. Leave the character clear of the
// flame, and move the circle to the opposite side near the right map edge.
fn layout(size: Vec2, feet: Vec2) -> (Vec2, f32) {
    let y = feet.y.clamp(size.y * 0.48, size.y * 0.89);
    let k = (y / 252.).min(size.x / 364.).min(1.32);
    let x = if feet.x + 178. * k <= size.x {
        feet.x + 74. * k
    } else {
        feet.x - 74. * k
    };
    (vec2(x.clamp(117. * k, size.x - 96. * k), y - 3. * k), k)
}

pub(super) fn draw(
    cache: &mut Option<Art>,
    state: &GameState,
    size: Vec2,
    now: Instant,
    low_graphics: bool,
) {
    let Some(s) = state.shenron.as_ref() else {
        return;
    };
    if i32::from(s.map_id) != state.map.map_id
        || i32::from(s.zone_id) != i32::from(state.map.zone_id)
    {
        return;
    }
    let Some((age, alpha, depart)) = phase(s, now) else {
        return;
    };
    if cache.as_ref().is_some_and(|art| art.kind != s.dragon_kind) {
        *cache = None;
    }
    let art = cache.get_or_insert_with(|| Art::new(s.dragon_kind));
    let feet = vec2(s.rx, s.ry) - super::actor_layer_camera(state);
    let (base, k) = layout(size, feet);
    let quiet = state.mod_config.reduce_effects || low_graphics;
    let t = if quiet { 0. } else { age };
    let white = |opacity: f32| Color::new(1., 1., 1., alpha * opacity);
    let night = if art.kind == 1 {
        Color::new(0.14, 0.028, 0.19, 0.74 * alpha)
    } else {
        Color::new(0.018, 0.079, 0.145, 0.74 * alpha)
    };
    draw_rectangle(0., 0., size.x, size.y, night);
    let glow = Rect::new(800., 104., 192., 192.);
    if !quiet && !state.mod_config.hide_background {
        for i in 0..2 {
            let side = i as f32;
            let pulse = (t * 3.2 + side * 1.8).cos();
            let tint = if art.kind == 1 {
                Color::new(1., 0.57, 0.96, alpha * 0.9)
            } else {
                white(0.9 + 0.1 * pulse)
            };
            let center = vec2(size.x * (0.21 + side * 0.59) + 6. * pulse, size.y * 0.26);
            sprite(
                &art.fx,
                Rect::new(384. * side, 0., 384., 300.),
                center,
                vec2(size.x * 0.40, size.y * 0.52),
                tint,
            );
        }
    }
    let floor = |x, y| base + vec2(x, y) * k;
    let warm = if art.kind == 2 {
        Color::new(0.14, 0.81, 1., 0.62 * alpha)
    } else {
        Color::new(1., 0.61, 0.045, 0.51 * alpha)
    };
    sprite(&art.fx, glow, floor(0., -34.), vec2(202., 214.) * k, warm);
    sprite(
        &art.fx,
        Rect::new(0., 304., 500., 200.),
        floor(0., -18.),
        vec2(215., 86.) * k,
        white(0.93 + 0.07 * (t * 5.).sin()),
    );
    if !quiet {
        for i in 0..55 {
            let f = i as f32;
            let travel = (f * 0.618 + t * (0.16 + 0.016 * (f % 6.))).fract();
            let x = (f * 44.6).sin() * (53. + travel * 76.) + 8. * (f + t * 2.).cos();
            let pos = floor(x, -travel * 218.);
            let src = Rect::new(514. + 52. * (f % 5.), 412., 44., 48.);
            sprite(
                &art.fx,
                src,
                pos,
                vec2(10., 12.) * k,
                white((travel * std::f32::consts::PI).sin()),
            );
        }
    }
    // The tail is at (303, 516) inside a 512 x 640 frame. Grow from the
    // circle and let the whole body rise off it during departure.
    let rise = if quiet {
        1.
    } else {
        1. - (1. - (age / 1.45).min(1.)).powi(3)
    };
    let frame = (t * 6.) as u32 % 4;
    let src = Rect::new(
        (frame % 2) as f32 * 512.,
        (frame / 2) as f32 * 640.,
        512.,
        640.,
    );
    let scale = 0.454 * k * rise;
    let tail = floor(0., -18. + (t * 2.).sin() * 2. - depart * 84.);
    if scale > 0.001 {
        sprite(
            &art.body,
            src,
            tail - (if art.kind == 2 {
                vec2(34., 289.)
            } else {
                vec2(47., 196.)
            }) * scale,
            src.size() * scale,
            white(1.),
        );
    }
    let fire = Rect::new(768. + 128. * ((t * 8.) as u32 % 2) as f32, 0., 128., 96.);
    sprite(
        &art.fx,
        fire,
        floor(0., -11.),
        vec2(40., 30.) * k,
        white(1.),
    );
    // Fixed star order and spacing keep all seven readable even at phone zoom.
    let balls = [
        (-44., -1., 2),
        (-32., -11., 1),
        (30., -11., 4),
        (44., -2., 5),
        (25., 8., 6),
        (0., 12., 3),
        (-25., 8., 0),
    ];
    for (x, y, index) in balls {
        let pulse = (t * 3. + index as f32).sin();
        let pos = floor(x, y + pulse * 0.7);
        let d = if y > 0. { 14.8 } else { 13.2 };
        sprite(&art.fx, glow, pos, Vec2::splat(44. * k), warm);
        let src = Rect::new(512. + 72. * index as f32, 309., 72., 72.);
        sprite(&art.fx, src, pos, Vec2::splat(d * k), white(1.));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn circle_and_horns_fit_small_and_wide_views() {
        for size in [
            vec2(320., 180.),
            vec2(640., 360.),
            vec2(520., 235.),
            vec2(120., 260.),
        ] {
            for pos in [Vec2::ZERO, size * 0.5, size, vec2(-600., 900.)] {
                let (center, k) = layout(size, pos);
                assert!(center.x >= 105. * k && center.x + 93. * k <= size.x);
                assert!(center.y >= 231. * k && center.y + 21. * k <= size.y);
            }
        }
    }
    #[test]
    fn packed_frames_fit_the_sheets() {
        for (png, dimensions) in [(BODY, (1024, 1280)), (FX, (1024, 512))] {
            let decoded = ::image::load_from_memory(png).unwrap();
            assert_eq!((decoded.width(), decoded.height()), dimensions);
        }
    }
}
