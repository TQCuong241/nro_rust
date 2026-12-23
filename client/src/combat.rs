use crate::assets::{EffectCharPaint, SkillPaint};
use std::f32::consts::{FRAC_PI_2, PI};

pub const SINZ: [i16; 91] = [
    0, 18, 36, 54, 71, 89, 107, 125, 143, 160, 178, 195, 213, 230, 248, 265, 282, 299, 316, 333,
    350, 367, 384, 400, 416, 433, 449, 465, 481, 496, 512, 527, 543, 558, 573, 587, 602, 616, 630,
    644, 658, 672, 685, 698, 711, 724, 737, 749, 761, 773, 784, 796, 807, 818, 828, 839, 849, 859,
    868, 878, 887, 896, 904, 912, 920, 928, 935, 943, 949, 956, 962, 968, 974, 979, 984, 989, 994,
    998, 1002, 1005, 1008, 1011, 1014, 1016, 1018, 1020, 1022, 1023, 1023, 1024, 1024,
];

#[must_use]
pub fn cosz(i: usize) -> i16 {
    if i <= 90 { SINZ[90 - i] } else { 0 }
}

#[must_use]
pub fn tanz(i: usize) -> i32 {
    let c = i32::from(cosz(i));
    if c == 0 {
        i32::MAX
    } else {
        (i32::from(SINZ[i]) << 10) / c
    }
}

#[must_use]
pub fn fixangle(angle: i32) -> i32 {
    angle.rem_euclid(360)
}

#[must_use]
pub fn sin(a: i32) -> i32 {
    let a = fixangle(a);
    if a < 90 {
        i32::from(SINZ[a as usize])
    } else if a < 180 {
        i32::from(SINZ[(180 - a) as usize])
    } else if a < 270 {
        -i32::from(SINZ[(a - 180) as usize])
    } else {
        -i32::from(SINZ[(360 - a) as usize])
    }
}

#[must_use]
pub fn cos(a: i32) -> i32 {
    let a = fixangle(a);
    if a < 90 {
        i32::from(cosz(a as usize))
    } else if a < 180 {
        -i32::from(cosz((180 - a) as usize))
    } else if a < 270 {
        -i32::from(cosz((a - 180) as usize))
    } else {
        i32::from(cosz((360 - a) as usize))
    }
}

#[must_use]
pub fn atan(a: i32) -> i32 {
    for i in 0..=90 {
        if tanz(i) >= a {
            return i as i32;
        }
    }
    0
}

#[must_use]
pub fn angle(dx: i32, dy: i32) -> i32 {
    if dx != 0 {
        let a = ((i64::from(dy).abs() << 10) / i64::from(dx).abs()).min(i64::from(i32::MAX)) as i32;
        let mut num = atan(a);
        if dy >= 0 && dx < 0 {
            num = 180 - num;
        }
        if dy < 0 && dx < 0 {
            num = 180 + num;
        }
        if dy < 0 && dx >= 0 {
            num = 360 - num;
        }
        num
    } else if dy <= 0 {
        270
    } else {
        90
    }
}

pub const ARROWINDEX: [i32; 18] = [
    0, 15, 37, 52, 75, 105, 127, 142, 165, 195, 217, 232, 255, 285, 307, 322, 345, 370,
];

pub const TRANSFORM: [u8; 16] = [0, 0, 0, 7, 6, 6, 6, 2, 2, 3, 3, 4, 5, 5, 5, 1];

pub const FRAME: [u8; 25] = [
    0, 1, 2, 1, 0, 1, 2, 1, 0, 1, 2, 1, 0, 1, 2, 1, 0, 1, 2, 1, 0, 1, 2, 1, 0,
];

#[must_use]
pub fn find_dir_index_from_angle(angle: i32) -> usize {
    for (i, window) in ARROWINDEX.windows(2).enumerate() {
        if angle >= window[0] && angle <= window[1] {
            if i >= 16 {
                return 0;
            }
            return i;
        }
    }
    0
}

#[must_use]
pub fn transform_to_rotation_and_flips(trans: u8) -> (f32, bool, bool) {
    match trans {
        0 => (0.0, false, false),
        1 => (0.0, false, true),
        2 => (0.0, true, false),
        3 => (PI, false, false),
        4 => (3.0 * FRAC_PI_2, true, false),
        5 => (FRAC_PI_2, false, false),
        6 => (3.0 * FRAC_PI_2, false, false),
        7 => (FRAC_PI_2, true, false),
        _ => (0.0, false, false),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SmallDartTrail {
    pub x: i16,
    pub y: i16,
    pub index: usize,
}

#[derive(Clone, Debug)]
pub struct ActiveDart {
    pub owner_id: Option<i32>,
    pub impact_effect_id: i16,
    pub attack_sent: bool,
    pub target_height: i16,
    pub horizontal_offset: i16,
    pub max_life: u16,
    pub is_monster: bool,
    pub dart_type: usize,
    pub x: i16,
    pub y: i16,
    pub vx: i32,
    pub vy: i32,
    pub va: i32,
    pub angle: i32,
    pub dx: i32,
    pub dy: i32,
    pub target_x: i16,
    pub target_y: i16,
    pub target_char_id: Option<i32>,
    pub target_mob_idx: Option<u8>,
    pub target_summon_id: Option<i32>,
    pub damage: i64,
    pub damage_mp: i64,
    pub authoritative_hp: Option<(i32, i64)>,
    pub life: u16,
    pub trails: Vec<SmallDartTrail>,
    pub done: bool,
    pub hit: bool,
}

impl ActiveDart {
    pub fn new_player_dart(
        char_x: i16,
        char_y: i16,
        _dir: i8,
        dart_type: usize,
        target_x: i16,
        target_y: i16,
        target_char_id: Option<i32>,
        target_mob_idx: Option<u8>,
        va_base: i32,
    ) -> Self {
        let ang = angle(
            i32::from(target_x) - i32::from(char_x),
            i32::from(target_y) - i32::from(char_y),
        );
        let va = if va_base > 0 { va_base } else { 256 };
        let vx = (va * cos(ang)) >> 10;
        let vy = (va * sin(ang)) >> 10;
        Self {
            owner_id: None,
            impact_effect_id: 80,
            attack_sent: false,
            target_height: 20,
            horizontal_offset: 0,
            max_life: 600,
            is_monster: false,
            dart_type,
            x: char_x,
            y: char_y,
            vx,
            vy,
            va,
            angle: ang,
            dx: 0,
            dy: 0,
            target_x,
            target_y,
            target_char_id,
            target_mob_idx,
            target_summon_id: None,
            damage: 0,
            damage_mp: 0,
            authoritative_hp: None,
            life: 0,
            trails: Vec::new(),
            done: false,
            hit: false,
        }
    }

    pub fn new_monster_dart(
        mob_x: i16,
        mob_y: i16,
        dart_type: usize,
        target_x: i16,
        target_y: i16,
        target_char_id: Option<i32>,
        damage: i64,
        damage_mp: i64,
        va_base: i32,
    ) -> Self {
        let ang = angle(
            i32::from(target_x) - i32::from(mob_x),
            i32::from(target_y) - i32::from(mob_y),
        );
        let va = if va_base > 0 { va_base } else { 256 };
        let vx = (va * cos(ang)) >> 10;
        let vy = (va * sin(ang)) >> 10;
        Self {
            owner_id: None,
            impact_effect_id: 81,
            attack_sent: true,
            target_height: 20,
            horizontal_offset: 0,
            max_life: 60,
            is_monster: true,
            dart_type,
            x: mob_x,
            y: mob_y,
            vx,
            vy,
            va,
            angle: ang,
            dx: 0,
            dy: 0,
            target_x,
            target_y,
            target_char_id,
            target_mob_idx: None,
            target_summon_id: None,
            damage,
            damage_mp,
            authoritative_hp: None,
            life: 0,
            trails: Vec::new(),
            done: false,
            hit: false,
        }
    }

    pub fn update(&mut self, n_update: usize, tail_len: usize) -> bool {
        if self.done {
            return false;
        }
        let steps = n_update.clamp(1, 64);
        for _ in 0..steps {
            if tail_len > 0 {
                self.trails.push(SmallDartTrail {
                    x: self.x,
                    y: self.y,
                    index: 0,
                });
            }
            self.dx =
                i32::from(self.target_x) + i32::from(self.horizontal_offset) - i32::from(self.x);
            self.dy = i32::from(self.target_y)
                - if self.is_monster {
                    10
                } else {
                    i32::from(self.target_height) / 2
                }
                - i32::from(self.y);
            self.life = self.life.saturating_add(1);

            let radius = if self.is_monster { 16 } else { 20 };
            if (self.dx.abs() < radius && self.dy.abs() < radius) || self.life > self.max_life {
                self.hit = true;
                self.done = true;
                return true;
            }

            let num2 = angle(self.dx, self.dy);
            if (num2 - self.angle).abs() < 90 || self.dx * self.dx + self.dy * self.dy > 4096 {
                let diff = num2 - self.angle;
                if diff.abs() < 15 {
                    self.angle = num2;
                } else if (diff >= 0 && diff < 180) || diff < -180 {
                    self.angle = fixangle(self.angle + 15);
                } else {
                    self.angle = fixangle(self.angle - 15);
                }
            }

            if self.va < 8192 {
                self.va += 1024;
            }
            self.vx = (self.va * cos(self.angle)) >> 10;
            self.vy = (self.va * sin(self.angle)) >> 10;
            self.dx += self.vx;
            self.x = (i32::from(self.x) + (self.dx >> 10)) as i16;
            self.dx &= 1023;
            self.dy += self.vy;
            self.y = (i32::from(self.y) + (self.dy >> 10)) as i16;
            self.dy &= 1023;
        }

        for trail in &mut self.trails {
            trail.index += 1;
        }
        self.trails.retain(|t| t.index < tail_len);
        false
    }
}

#[derive(Clone, Debug)]
pub struct ActiveArrow {
    pub owner_id: Option<i32>,
    pub impact_effect_id: i16,
    pub attack_sent: bool,
    pub target_width: i16,
    pub target_height: i16,
    pub arrow_type: usize,
    pub ax: i16,
    pub ay: i16,
    pub ax_to: i16,
    pub ay_to: i16,
    pub avx: i32,
    pub avy: i32,
    pub adx: i32,
    pub ady: i32,
    pub target_char_id: Option<i32>,
    pub target_mob_idx: Option<u8>,
    pub target_summon_id: Option<i32>,
    pub life: u16,
    pub done: bool,
    pub hit: bool,
}

impl ActiveArrow {
    pub fn new(
        arrow_type: usize,
        start_x: i16,
        start_y: i16,
        target_x: i16,
        target_y: i16,
        target_char_id: Option<i32>,
        target_mob_idx: Option<u8>,
    ) -> Self {
        Self {
            owner_id: None,
            impact_effect_id: 80,
            attack_sent: false,
            target_width: 24,
            target_height: 32,
            arrow_type,
            ax: start_x,
            ay: start_y,
            ax_to: target_x,
            ay_to: target_y,
            avx: 0,
            avy: 0,
            adx: 0,
            ady: 0,
            target_char_id,
            target_mob_idx,
            target_summon_id: None,
            life: 10,
            done: false,
            hit: false,
        }
    }

    pub fn update(&mut self) -> bool {
        if self.done {
            return false;
        }
        let dx = i32::from(self.ax_to) - i32::from(self.ax);
        let dy = i32::from(self.ay_to) - i32::from(self.ay);
        let num4 = if dx.abs() + dy.abs() < 60 { 3 } else { 4 };

        if self.ax != self.ax_to {
            if dx.abs() < 5 {
                self.ax = self.ax_to;
            } else {
                self.avx = dx << 2;
                self.adx += self.avx;
                self.ax = (i32::from(self.ax) + (self.adx >> num4)) as i16;
                self.adx &= 15;
            }
        }
        if self.ay != self.ay_to {
            if dy.abs() < 5 {
                self.ay = self.ay_to;
            } else {
                self.avy = dy << 2;
                self.ady += self.avy;
                self.ay = (i32::from(self.ay) + (self.ady >> num4)) as i16;
                self.ady &= 15;
            }
        }

        if self.life > 0 {
            self.life -= 1;
        }
        if self.life == 0
            || ((i32::from(self.ax) - i32::from(self.ax_to)).abs()
                <= i32::from(self.target_width) / 4
                && (i32::from(self.ay) - i32::from(self.ay_to)).abs()
                    <= i32::from(self.target_height) / 4)
        {
            self.hit = true;
            self.done = true;
            return true;
        }
        false
    }
}

#[derive(Clone, Debug)]
pub struct ActiveServerEffect {
    pub bottom_centered: bool,
    pub eff_id: i16,
    pub x: i16,
    pub y: i16,
    pub char_id: Option<i32>,
    pub mob_idx: Option<u8>,
    pub frame_index: usize,
    pub loop_count: i16,
    pub trans: u8,
    pub done: bool,
}

impl ActiveServerEffect {
    pub fn new_at_pos(eff_id: i16, x: i16, y: i16, loop_count: i16, trans: u8) -> Self {
        Self {
            bottom_centered: false,
            eff_id,
            x,
            y,
            char_id: None,
            mob_idx: None,
            frame_index: 0,
            loop_count: loop_count.max(1),
            trans,
            done: false,
        }
    }

    pub fn new_on_char(eff_id: i16, char_id: i32, x: i16, y: i16, loop_count: i16) -> Self {
        Self {
            bottom_centered: false,
            eff_id,
            x,
            y,
            char_id: Some(char_id),
            mob_idx: None,
            frame_index: 0,
            loop_count: loop_count.max(1),
            trans: 0,
            done: false,
        }
    }

    pub fn new_on_mob(eff_id: i16, mob_idx: u8, x: i16, y: i16, loop_count: i16) -> Self {
        Self {
            bottom_centered: false,
            eff_id,
            x,
            y,
            char_id: None,
            mob_idx: Some(mob_idx),
            frame_index: 0,
            loop_count: loop_count.max(1),
            trans: 0,
            done: false,
        }
    }

    pub fn update(&mut self, total_frames: usize) {
        if self.done {
            return;
        }
        self.frame_index += 1;
        if self.frame_index >= total_frames.max(1) {
            self.loop_count -= 1;
            if self.loop_count <= 0 {
                self.done = true;
            } else {
                self.frame_index = 0;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlyTextColor {
    Red,
    Orange,
    Fatal,
    Green,
    Miss,
    Yellow,
    Soul,
}

#[derive(Clone, Debug)]
pub struct FlyText {
    pub text: String,
    pub x: i16,
    pub y: i16,
    pub dy: i16,
    pub y_to: i16,
    pub state: i16,
    pub time: u8,
    pub age: u8,
    pub color: FlyTextColor,
    pub done: bool,
}

impl FlyText {
    pub fn new(text: String, x: i16, y: i16, color: FlyTextColor) -> Self {
        Self {
            text,
            x,
            y,
            dy: -5,
            y_to: 10,
            state: 0,
            time: 0,
            age: 0,
            color,
            done: false,
        }
    }

    pub fn update(&mut self) {
        if self.done {
            return;
        }
        self.age = self.age.saturating_add(1);
        if self.state <= self.y_to {
            self.y += self.dy;
            self.state += self.dy.abs();
        } else {
            self.time += 1;
            if self.time >= 25 {
                self.done = true;
            }
        }
    }
}

/// Lightweight, allocation-free kinetic impact burst spawned when an attack lands
/// (diagonal slash flash, radial hit sparks, and golden shockwave ring on critical hits).
#[derive(Clone, Copy, Debug)]
pub struct AttackImpact {
    pub x: i16,
    pub y: i16,
    pub critical: bool,
    pub tick: u8,
    pub max_ticks: u8,
    pub seed: u32,
}

impl AttackImpact {
    #[must_use]
    pub const fn new(x: i16, y: i16, critical: bool, seed: u32) -> Self {
        Self {
            x,
            y,
            critical,
            tick: 0,
            max_ticks: if critical { 11 } else { 7 },
            seed,
        }
    }

    pub fn update(&mut self) {
        self.tick = self.tick.saturating_add(1);
    }

    #[must_use]
    pub const fn done(&self) -> bool {
        self.tick >= self.max_ticks
    }
}

/// Ghostly soul wisp pulled from a slain mob straight into the Vạn Hồn Phiên flag
/// when the killer wears the Cải trang Vương Lâm (#1813) + Vạn Hồn Phiên (#1814) combo.
#[derive(Clone, Copy, Debug)]
pub struct SoulWispEffect {
    pub start_x: f32,
    pub start_y: f32,
    pub ctrl1_x: f32,
    pub ctrl1_y: f32,
    pub ctrl2_x: f32,
    pub ctrl2_y: f32,
    pub target_player_id: i32,
    pub fallback_x: f32,
    pub fallback_y: f32,
    pub delay_ticks: u8,
    pub tick: u8,
    pub max_ticks: u8,
    pub phase: f32,
    pub is_primary: bool,
    pub seed: u32,
}

impl SoulWispEffect {
    #[must_use]
    pub fn new(
        start_x: f32,
        start_y: f32,
        target_player_id: i32,
        target_x: f32,
        target_y: f32,
        delay_ticks: u8,
        max_ticks: u8,
        arc_sign: f32,
        arc_scale: f32,
        is_primary: bool,
        seed: u32,
    ) -> Self {
        let dx = target_x - start_x;
        let dy = target_y - start_y;
        let dist = dx.hypot(dy).max(24.0);
        let nx = -dy / dist;
        let ny = dx / dist;
        let lift = (34.0 + dist * 0.18).min(88.0) * arc_scale;
        let side = (26.0 + dist * 0.16).min(78.0) * arc_sign * arc_scale;
        let ctrl1_x = start_x + dx * 0.22 + nx * side;
        let ctrl1_y = start_y + dy * 0.18 - lift + ny * side * 0.35;
        let ctrl2_x = start_x + dx * 0.72 - nx * (side * 0.45);
        let ctrl2_y = target_y - lift * 0.55;
        Self {
            start_x,
            start_y,
            ctrl1_x,
            ctrl1_y,
            ctrl2_x,
            ctrl2_y,
            target_player_id,
            fallback_x: target_x,
            fallback_y: target_y,
            delay_ticks,
            tick: 0,
            max_ticks: max_ticks.max(10),
            phase: ((seed % 360) as f32).to_radians(),
            is_primary,
            seed,
        }
    }

    pub fn update(&mut self) -> bool {
        if self.done() {
            return false;
        }
        if self.delay_ticks > 0 {
            self.delay_ticks -= 1;
            return false;
        }
        self.tick = self.tick.saturating_add(1);
        self.done()
    }

    #[must_use]
    pub const fn done(&self) -> bool {
        self.tick >= self.max_ticks
    }

    #[must_use]
    pub fn progress(&self) -> f32 {
        (f32::from(self.tick) / f32::from(self.max_ticks.max(1))).clamp(0.0, 1.0)
    }

    #[must_use]
    pub fn position_at(&self, t: f32, target_x: f32, target_y: f32) -> (f32, f32) {
        let t = t.clamp(0.0, 1.0);
        // Accelerate cleanly into the Vạn Hồn Phiên banner as the spirit gets absorbed.
        let u = t.powf(1.28);
        let inv = 1.0 - u;
        let inv2 = inv * inv;
        let inv3 = inv2 * inv;
        let u2 = u * u;
        let u3 = u2 * u;
        let bx = inv3 * self.start_x
            + 3.0 * inv2 * u * self.ctrl1_x
            + 3.0 * inv * u2 * self.ctrl2_x
            + u3 * target_x;
        let by = inv3 * self.start_y
            + 3.0 * inv2 * u * self.ctrl1_y
            + 3.0 * inv * u2 * self.ctrl2_y
            + u3 * target_y;
        // Subtle ghostly sinusoidal flutter that damps cleanly to zero on arrival.
        let wobble_amp = 6.5 * (1.0 - u) * u.sqrt();
        let angle = u * 11.0 + self.phase;
        let wx = angle.sin() * wobble_amp;
        let wy = (angle * 0.85).cos() * (wobble_amp * 0.6);
        (bx + wx, by + wy)
    }
}

/// Dark-violet & ghostly-cyan shockwave burst rendered right on the Vạn Hồn Phiên flag
/// when a slain mob's spirit gets absorbed into the banner.
#[derive(Clone, Copy, Debug)]
pub struct SoulAbsorbBurst {
    pub target_player_id: i32,
    pub fallback_x: f32,
    pub fallback_y: f32,
    pub tick: u8,
    pub max_ticks: u8,
    pub seed: u32,
}

impl SoulAbsorbBurst {
    #[must_use]
    pub const fn new(target_player_id: i32, fallback_x: f32, fallback_y: f32, seed: u32) -> Self {
        Self {
            target_player_id,
            fallback_x,
            fallback_y,
            tick: 0,
            max_ticks: 18,
            seed,
        }
    }

    pub fn update(&mut self) {
        self.tick = self.tick.saturating_add(1);
    }

    #[must_use]
    pub const fn done(&self) -> bool {
        self.tick >= self.max_ticks
    }
}

/// Sprite icon IDs for the Set Kích Hoạt Liên Hoàn (Set Slug 5 món) golden rapid-barrage effect.
pub const HOA_LONG_ORB_ICON: i16 = 22792;
pub const HOA_LONG_POSE_ICONS: [i16; 3] = [22793, 22794, 22795];
pub const HOA_LONG_SLASH_R_ICON: i16 = 22805;
pub const HOA_LONG_SLASH_L_ICON: i16 = 22806;
pub const HOA_LONG_BEAM_ICON: i16 = 22807;
pub const HOA_LONG_XCROSS_ICON: i16 = 22808;
pub const HOA_LONG_ALL_ICONS: [i16; 8] = [
    HOA_LONG_ORB_ICON,
    22793,
    22794,
    22795,
    HOA_LONG_SLASH_R_ICON,
    HOA_LONG_SLASH_L_ICON,
    HOA_LONG_BEAM_ICON,
    HOA_LONG_XCROSS_ICON,
];

/// Stationary golden Fire Dragon rapid-barrage visual triggered when casting Liên Hoàn
/// (`skill_id 107..=113`) while wearing the full 5-piece Set Kích Hoạt Liên Hoàn (Set Slug).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoaLongLienHoanEffect {
    pub caster_id: i32,
    pub caster_x: i16,
    pub caster_y: i16,
    pub target_x: i16,
    pub target_y: i16,
    pub dir: i8,
    pub tick: u8,
    pub max_ticks: u8,
    pub seed: u32,
}

impl HoaLongLienHoanEffect {
    #[must_use]
    pub const fn new(
        caster_id: i32,
        caster_x: i16,
        caster_y: i16,
        target_x: i16,
        target_y: i16,
        dir: i8,
        seed: u32,
    ) -> Self {
        Self {
            caster_id,
            caster_x,
            caster_y,
            target_x,
            target_y,
            dir: if dir < 0 { -1 } else { 1 },
            tick: 0,
            max_ticks: 22,
            seed,
        }
    }

    pub fn update(&mut self) {
        self.tick = self.tick.saturating_add(1);
    }

    #[must_use]
    pub const fn done(&self) -> bool {
        self.tick >= self.max_ticks
    }

    #[must_use]
    pub fn progress(&self) -> f32 {
        (f32::from(self.tick) / f32::from(self.max_ticks.max(1))).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug)]
pub enum AttackEvent {
    SpawnDart {
        dart_type: usize,
        adx: i16,
        ady: i16,
    },
    SpawnArrow {
        arrow_type: usize,
        adx: i16,
        ady: i16,
    },
    Strike,
}

#[derive(Clone, Debug)]
pub struct AttackState {
    pub skill_paint_id: i16,
    pub animation_paint_id: i16,
    pub s_type: u8,
    pub index_skill: usize,
    pub display_index: usize,
    pub overlays: [Option<SkillOverlay>; 3],
    pub eff0_frame: usize,
    pub eff1_frame: usize,
    pub eff2_frame: usize,
    pub target_mob_idx: Option<u8>,
    pub target_summon_id: Option<i32>,
    pub target_char_id: Option<i32>,
    pub other_mobs: Vec<u8>,
    pub other_chars: Vec<i32>,
    pub spawned_projectile: bool,
    pub attack_sent: bool,
    pub finished: bool,
    pub visual_only: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SkillOverlay {
    pub effect_id: i16,
    pub frame: usize,
    pub dx: i16,
    pub dy: i16,
}

impl AttackState {
    pub fn new(
        skill_paint_id: i16,
        s_type: u8,
        target_mob_idx: Option<u8>,
        target_char_id: Option<i32>,
    ) -> Self {
        Self {
            skill_paint_id,
            animation_paint_id: skill_paint_id,
            s_type,
            index_skill: 0,
            display_index: 0,
            overlays: [None; 3],
            eff0_frame: 0,
            eff1_frame: 0,
            eff2_frame: 0,
            target_mob_idx,
            target_summon_id: None,
            target_char_id,
            other_mobs: Vec::new(),
            other_chars: Vec::new(),
            spawned_projectile: false,
            attack_sent: false,
            finished: false,
            visual_only: false,
        }
    }

    #[must_use]
    pub fn current_cf(&self, skill_paint: &SkillPaint) -> usize {
        let seq = if self.s_type == 0 {
            &skill_paint.skill_stand
        } else {
            &skill_paint.skill_fly
        };
        if seq.is_empty() {
            return 0;
        }
        let idx = self.display_index.min(seq.len() - 1);
        usize::try_from(seq[idx].status).unwrap_or(0)
    }

    pub fn advance(&mut self, skill_paint: &SkillPaint) -> Option<AttackEvent> {
        if self.finished {
            return None;
        }
        let seq = if self.s_type == 0 {
            &skill_paint.skill_stand
        } else {
            &skill_paint.skill_fly
        };
        if seq.is_empty() || self.index_skill >= seq.len() {
            self.finished = true;
            return None;
        }
        let info = seq[self.index_skill];
        self.display_index = self.index_skill;
        let mut event = None;
        if info.arrow_id != 0 && !self.spawned_projectile {
            self.spawned_projectile = true;
            if info.arrow_id >= 100 {
                event = Some(AttackEvent::SpawnDart {
                    dart_type: usize::try_from(info.arrow_id - 100).unwrap_or(0),
                    adx: info.adx,
                    ady: info.ady,
                });
            } else if info.arrow_id > 0 {
                event = Some(AttackEvent::SpawnArrow {
                    arrow_type: usize::try_from(info.arrow_id - 1).unwrap_or(0),
                    adx: info.adx,
                    ady: info.ady,
                });
            }
        }
        if self.index_skill == seq.len().saturating_sub(1) && event.is_none() {
            event = Some(AttackEvent::Strike);
        }
        self.eff0_frame += 1;
        self.eff1_frame += 1;
        self.eff2_frame += 1;
        self.index_skill += 1;
        if self.index_skill >= seq.len() {
            self.finished = true;
        }
        event
    }

    pub fn update_overlays(&mut self, skill: &SkillPaint, effects: &[EffectCharPaint]) {
        let sequence = if self.s_type == 0 {
            &skill.skill_stand
        } else {
            &skill.skill_fly
        };
        let Some(info) = sequence.get(self.index_skill) else {
            return;
        };
        for (slot, (effect_id, dx, dy)) in self.overlays.iter_mut().zip([
            (info.eff_s0_id, info.e0dx, info.e0dy),
            (info.eff_s1_id, info.e1dx, info.e1dy),
            (info.eff_s2_id, info.e2dx, info.e2dy),
        ]) {
            if effect_id > 0 {
                *slot = Some(SkillOverlay {
                    effect_id,
                    frame: 0,
                    dx,
                    dy,
                });
            } else if let Some(overlay) = slot {
                overlay.frame += 1;
                let length = usize::try_from(overlay.effect_id - 1)
                    .ok()
                    .and_then(|index| effects.get(index))
                    .map_or(0, |effect| effect.arr_ef_info.len());
                if overlay.frame >= length {
                    *slot = None;
                } else {
                    if overlay.dx == 0 {
                        overlay.dx = dx;
                    }
                    if overlay.dy == 0 {
                        overlay.dy = dy;
                    }
                }
            }
        }
    }
}

#[must_use]
pub fn resolve_skill_combo(skill_id: i16, seed: u32) -> i16 {
    let base = match skill_id {
        0..=6 => 0,
        14..=20 => 14,
        28..=34 => 28,
        63..=69 => 63,
        107..=109 => 107,
        _ => return skill_id,
    };
    let range = (skill_id - base + 4) as u32;
    base + (seed % range).saturating_sub(1).min(6) as i16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{
        SkillInfoPaint, SkillPaint, parse_arrows, parse_darts, parse_effects, parse_skills,
    };
    use crate::state::{GameState, MobEntity, MobTemplate};
    use std::fs;
    use std::path::Path;

    #[test]
    fn integer_trigonometry_matches_csharp_res_values() {
        assert_eq!(sin(0), 0);
        assert_eq!(sin(90), 1024);
        assert_eq!(sin(180), 0);
        assert_eq!(sin(270), -1024);

        assert_eq!(cos(0), 1024);
        assert_eq!(cos(90), 0);
        assert_eq!(cos(180), -1024);
        assert_eq!(cos(270), 0);

        assert_eq!(angle(100, 0), 0);
        assert_eq!(angle(0, 100), 90);
        assert_eq!(angle(-100, 0), 180);
        assert_eq!(angle(0, -100), 270);
    }

    #[test]
    fn arrow_direction_index_and_transforms() {
        let dir0 = find_dir_index_from_angle(0);
        assert_eq!(dir0, 0);
        let (rot, fx, fy) = transform_to_rotation_and_flips(TRANSFORM[dir0]);
        assert_eq!(rot, 0.0);
        assert!(!fx);
        assert!(!fy);

        let dir_down = find_dir_index_from_angle(90);
        assert!(dir_down > 0);
    }

    #[test]
    fn dart_homes_towards_target_and_hits() {
        let mut dart = ActiveDart::new_monster_dart(100, 100, 0, 120, 100, Some(1), 500, 0, 256);
        assert_eq!(dart.x, 100);
        assert_eq!(dart.y, 100);
        assert!(!dart.done);

        let mut hit = false;
        for _ in 0..100 {
            if dart.update(1, 4) {
                hit = true;
                break;
            }
        }
        assert!(hit);
        assert!(dart.hit);
        assert!(dart.done);
    }

    #[test]
    fn arrow_smooths_towards_target() {
        let mut arrow = ActiveArrow::new(0, 50, 50, 60, 50, Some(1), None);
        assert_eq!(arrow.ax, 50);
        assert!(!arrow.done);

        let mut hit = false;
        for _ in 0..20 {
            if arrow.update() {
                hit = true;
                break;
            }
        }
        assert!(hit);
        assert!(arrow.hit);
        assert!(arrow.done);
    }

    #[test]
    fn server_effect_loops_and_finishes() {
        let mut effect = ActiveServerEffect::new_at_pos(80, 100, 100, 2, 0);
        assert_eq!(effect.loop_count, 2);
        assert!(!effect.done);

        for _ in 0..3 {
            effect.update(4);
        }
        assert_eq!(effect.loop_count, 2);

        effect.update(4);
        assert_eq!(effect.loop_count, 1);

        for _ in 0..4 {
            effect.update(4);
        }
        assert!(effect.done);
    }

    #[test]
    fn fly_text_moves_up_and_expires() {
        let mut text = FlyText::new("12345".to_string(), 100, 100, FlyTextColor::Orange);
        assert_eq!(text.y, 100);
        assert!(!text.done);

        while text.state < text.y_to {
            text.update();
        }
        assert!(text.y < 100);

        for _ in 0..30 {
            text.update();
        }
        assert!(text.done);
    }

    #[test]
    fn attack_state_advances_and_emits_events() {
        let skill = SkillPaint {
            id: 1,
            effect_happen_on_mob: 80,
            num_eff: 1,
            skill_stand: vec![
                SkillInfoPaint {
                    status: 9,
                    eff_s0_id: 1,
                    arrow_id: 0,
                    ..Default::default()
                },
                SkillInfoPaint {
                    status: 10,
                    eff_s0_id: 1,
                    arrow_id: 102,
                    ..Default::default()
                },
                SkillInfoPaint {
                    status: 11,
                    eff_s0_id: 0,
                    arrow_id: 0,
                    ..Default::default()
                },
            ],
            skill_fly: Vec::new(),
        };

        let mut attack = AttackState::new(1, 0, Some(5), None);
        assert_eq!(attack.current_cf(&skill), 9);

        let ev1 = attack.advance(&skill);
        assert!(ev1.is_none());
        assert_eq!(attack.current_cf(&skill), 9);

        let ev2 = attack.advance(&skill);
        assert_eq!(attack.current_cf(&skill), 10);
        match ev2 {
            Some(AttackEvent::SpawnDart { dart_type, .. }) => assert_eq!(dart_type, 2),
            other => panic!("expected SpawnDart, got {other:?}"),
        }

        let ev3 = attack.advance(&skill);
        match ev3 {
            Some(AttackEvent::Strike) => {}
            other => panic!("expected Strike, got {other:?}"),
        }
        assert!(attack.finished);
    }

    #[test]
    fn local_update_data_files_decode_successfully() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data/update_data");
        if let Ok(dart_bytes) = fs::read(data_dir.join("dart")) {
            let darts = parse_darts(&dart_bytes).expect("parse darts failed");
            assert!(!darts.is_empty());
        }
        if let Ok(arrow_bytes) = fs::read(data_dir.join("arrow")) {
            let arrows = parse_arrows(&arrow_bytes).expect("parse arrows failed");
            assert!(!arrows.is_empty());
        }
        if let Ok(effect_bytes) = fs::read(data_dir.join("effect")) {
            let effects = parse_effects(&effect_bytes).expect("parse effects failed");
            assert!(!effects.is_empty());
        }
        if let Ok(skill_bytes) = fs::read(data_dir.join("skill")) {
            let skills = parse_skills(&skill_bytes).expect("parse skills failed");
            assert!(!skills.is_empty());
        }
    }

    #[test]
    fn mob_ai_walks_and_bounces_at_boundaries() {
        let mut state = GameState::new("127.0.0.1".to_string(), 14445);
        state.mob_templates.push(MobTemplate {
            id: 1,
            mob_type: 1,
            name: "Mộc nhân".to_string(),
            max_hp: 1000,
            range_move: 20,
            speed: 5,
            dart_type: 0,
        });
        state.map.mobs.push(MobEntity {
            index: 0,
            template_id: 1,
            x: 100,
            y: 100,
            x_first: 100,
            y_first: 100,
            dir: 1,
            status: 5, // MA_WALK
            hp: 1000,
            max_hp: 1000,
            ..Default::default()
        });

        // Tick several times
        for _ in 0..10 {
            crate::mob::tick_mobs(&mut state);
        }
        let mob = &state.map.mobs[0];
        // Must stay bounded within x_first +/- range_move (with overshoot bounce)
        assert!(mob.x >= 75 && mob.x <= 125);
    }

    #[test]
    fn attack_impact_advances_and_expires_and_respects_cap() {
        let mut normal = AttackImpact::new(120, 240, false, 42);
        let mut crit = AttackImpact::new(120, 240, true, 99);
        assert!(crit.max_ticks > normal.max_ticks);
        for _ in 0..normal.max_ticks {
            assert!(!normal.done());
            normal.update();
        }
        assert!(normal.done());
        assert!(!crit.done());
        while !crit.done() {
            crit.update();
        }
        assert!(crit.done());

        let mut state = GameState::new("127.0.0.1".to_string(), 14445);
        for i in 0..40 {
            state.spawn_attack_impact(100 + i, 200, i % 5 == 0);
        }
        assert_eq!(state.attack_impacts.len(), 28);
        assert_eq!(state.screen_shock, 0);

        state.mod_config.reduce_effects = true;
        state.attack_impacts.clear();
        state.spawn_attack_impact(100, 200, true);
        assert!(state.attack_impacts.is_empty());
    }

    #[test]
    fn hoa_long_lien_hoan_triggers_only_with_full_five_piece_slug_set() {
        use crate::state::{ItemEntry, ItemOptionValue};

        let make_piece = |option_id: u16| -> Option<ItemEntry> {
            Some(ItemEntry {
                template_id: 1,
                quantity: 1,
                options: vec![ItemOptionValue {
                    option_id,
                    param: 0,
                }],
                ..Default::default()
            })
        };

        let mut eq = vec![
            make_piece(251),
            make_piece(254),
            make_piece(251),
            make_piece(254),
            make_piece(251),
        ];
        assert!(GameState::equipment_has_lien_hoan_set(&eq));

        // Missing one piece or wrong set option should not trigger
        eq[4] = make_piece(250);
        assert!(!GameState::equipment_has_lien_hoan_set(&eq));
        eq[4] = None;
        assert!(!GameState::equipment_has_lien_hoan_set(&eq));

        // Lifecycle advances cleanly and clears when done
        let mut fx = HoaLongLienHoanEffect::new(1, 100, 200, 220, 200, 1, 42);
        assert_eq!(fx.dir, 1);
        for _ in 0..fx.max_ticks {
            assert!(!fx.done());
            fx.update();
        }
        assert!(fx.done());
    }

    #[test]
    fn van_hon_phien_soul_flight_tracks_banner_and_triggers_absorption_burst() {
        let mut state = GameState::new("127.0.0.1".to_string(), 14445);
        state.player.id = 77;
        state.player.x = 200;
        state.player.y = 300;
        state.player.dir = 1;
        state.player.equipment = vec![None; 9];
        state.player.equipment[8] = Some(crate::state::ItemEntry {
            slot: 8,
            template_id: crate::state::VAN_HON_PHIEN_BANNER_TEMPLATE_ID,
            quantity: 1,
            info: String::new(),
            content: String::new(),
            options: vec![crate::state::ItemOptionValue {
                option_id: crate::state::VAN_HON_PHIEN_PROGRESS_OPTION_ID,
                param: 120,
            }],
        });
        assert!(!state.local_has_van_hon_phien_combo());

        state.player.equipment[5] = Some(crate::state::ItemEntry {
            slot: 5,
            template_id: crate::state::VAN_HON_PHIEN_COSTUME_TEMPLATE_ID,
            quantity: 1,
            info: String::new(),
            content: String::new(),
            options: Vec::new(),
        });
        assert!(state.local_has_van_hon_phien_combo());
        assert_eq!(
            state.format_option(&crate::state::ItemOptionValue {
                option_id: crate::state::VAN_HON_PHIEN_PROGRESS_OPTION_ID,
                param: 120,
            }),
            "Tích hồn: 120/10000 lính (CT Vương Lâm)"
        );

        state.spawn_van_hon_phien_soul_flight(320.0, 280.0, 77);
        assert_eq!(state.soul_wisps.len(), 3);
        assert!(state.soul_bursts.is_empty());

        // Move the player mid-flight so the wisps home dynamically into the moving banner!
        state.player.x = 260;
        for _ in 0..40 {
            crate::combat_runtime::tick_effects(&mut state);
        }
        assert!(state.soul_wisps.is_empty());
        assert!(state.soul_bursts.is_empty());
        assert!(state
            .fly_texts
            .iter()
            .any(|text| text.text == "+1 Hồn" && text.color == FlyTextColor::Soul));
    }
}
