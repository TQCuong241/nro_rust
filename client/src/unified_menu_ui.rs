use super::*;
use crate::clock::Instant;
use std::time::Duration;

pub(super) const FRAME_BORDER: Color = Color::from_rgba(104, 60, 14, 255);
pub(super) const FRAME_BG_TOP: Color = Color::from_rgba(255, 242, 220, 255);
pub(super) const FRAME_BG_BOT: Color = Color::from_rgba(248, 220, 182, 255);

const CARD_BORDER: Color = Color::from_rgba(104, 62, 12, 255);
pub(super) const CARD_BG_TOP: Color = Color::from_rgba(255, 246, 230, 255);
const CARD_BG_BOT: Color = Color::from_rgba(250, 224, 188, 255);

pub(super) const TAB_INACTIVE_BORDER: Color = Color::from_rgba(110, 68, 16, 255);
pub(super) const TAB_INACTIVE_TOP: Color = Color::from_rgba(255, 245, 226, 255);
pub(super) const TAB_INACTIVE_BOT: Color = Color::from_rgba(246, 218, 178, 255);

pub(super) const TAB_ACTIVE_BORDER: Color = Color::from_rgba(36, 102, 34, 255);
pub(super) const TAB_ACTIVE_TOP: Color = Color::from_rgba(210, 242, 202, 255);
pub(super) const TAB_ACTIVE_BOT: Color = Color::from_rgba(166, 224, 158, 255);

pub(super) const INK_DARK: Color = Color::from_rgba(50, 24, 5, 255);
pub(super) const INK_ACTIVE_GREEN: Color = Color::from_rgba(32, 65, 20, 255);
const INK_RED: Color = Color::from_rgba(245, 20, 18, 255);
pub(super) const DIVIDER_ORANGE: Color = Color::from_rgba(203, 97, 33, 255);
const DIVIDER_BROWN: Color = Color::from_rgba(115, 83, 54, 255);
const STAT_ICON_IDS: [i16; 5] = [567, 569, 568, 721, 719];
const MENU_TABS: [(&str, ActivePanel); 7] = [
    ("Nhiệm Vụ", ActivePanel::Quests),
    ("Đệ Tử", ActivePanel::Pet),
    ("Kĩ Năng", ActivePanel::Skills),
    ("Hành Trang", ActivePanel::Inventory),
    ("Bang Hội", ActivePanel::Clan),
    ("Mod", ActivePanel::ModSettings),
    ("Chức Năng", ActivePanel::MainMenu),
];
const SKILLS_SUBTABS: [&str; 4] = ["Chỉ Số", "Kĩ Năng", "Nhân Vật", "Tổng Quan"];
const CHARACTER_SKILLS_SUBTAB: usize = 2;

/// Persistent sub-tab selection for the unified menu.
#[derive(Default)]
pub(super) struct UnifiedMenuState {
    pub skills_subtab: usize,
    pub last_stats_req: Option<Instant>,
    pub opened_at: Option<Instant>,
    keyboard: MenuKeyboard,
    quest_focus: Option<(i16, i8, u32)>,
}

const MAIN_TABS: usize = 0;
const SUBTABS: usize = 1;
const ROWS: usize = 2;

#[derive(Default)]
struct MenuKeyboard {
    panel: Option<ActivePanel>,
    focus: Option<(usize, usize)>,
    counts: [usize; 3],
    defaults: [usize; 3],
    activate: bool,
    suspended: bool,
}

impl MenuKeyboard {
    fn update(&mut self, panel: ActivePanel, active_tab: usize, enabled: bool) {
        if self.panel != Some(panel) {
            *self = Self { panel: Some(panel), ..Self::default() };
        }
        self.counts[MAIN_TABS] = MENU_TABS.len();
        self.defaults[MAIN_TABS] = active_tab;
        if self.focus.is_some_and(|(group, index)| index >= self.counts[group]) {
            self.focus = Some((MAIN_TABS, active_tab));
        }
        self.activate = false;
        self.suspended = !enabled;
        if enabled && (is_mouse_button_pressed(MouseButton::Left) || mouse_wheel().1 != 0.0) {
            self.focus = None;
        }
        if enabled {
            let backwards_group = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
            let previous = is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::Up);
            let next = is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::Down);
            if is_key_pressed(KeyCode::Tab) {
                self.move_group(backwards_group);
            } else if previous || next {
                self.move_item(previous, active_tab);
            } else if self.focus.is_some() {
                self.activate = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
            }
        }
        self.counts[SUBTABS..].fill(0);
    }

    fn move_group(&mut self, backwards: bool) {
        let step = if backwards { -1 } else { 1 };
        let start = self.focus.map_or(
            if backwards { 0 } else { -1 },
            |(group, _)| group as i32,
        );
        let groups = self.counts.len() as i32;
        for distance in 1..=groups {
            let group = (start + step * distance).rem_euclid(groups) as usize;
            if self.counts[group] > 0 {
                self.focus = Some((group, self.defaults[group]));
                return;
            }
        }
    }

    fn move_item(&mut self, backwards: bool, active_tab: usize) {
        let (group, index) = self.focus.unwrap_or((MAIN_TABS, active_tab));
        let count = self.counts[group];
        if count > 0 {
            let step = if backwards { count - 1 } else { 1 };
            self.focus = Some((group, (index + step) % count));
        }
    }

    fn register(&mut self, group: usize, count: usize, default: usize) -> Option<usize> {
        self.counts[group] = count;
        self.defaults[group] = default.min(count.saturating_sub(1));
        if self.suspended {
            return None;
        }
        if let Some((focused_group, index)) = self.focus.filter(|(g, _)| *g == group) {
            if index < count {
                return Some(index);
            }
            self.activate = false;
            self.focus = Some((focused_group, self.defaults[group]));
            return (count > 0).then_some(self.defaults[group]);
        }
        None
    }
}

pub(super) fn draw_keyboard_focus(rect: Rect) {
    let rect = inset(rect, 2.0);
    draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 2.0, rgb(0x184fa7));
}

impl UnifiedMenuState {
    pub fn reset(&mut self) {
        self.opened_at = None;
        self.keyboard = MenuKeyboard::default();
        self.quest_focus = None;
    }

    pub(super) fn keyboard_rows(&mut self, count: usize) -> (Option<usize>, bool) {
        let focused = self.keyboard.register(ROWS, count, 0);
        (focused, focused.is_some() && self.keyboard.activate)
    }

    pub fn on_open(&mut self) {
        if self.opened_at.is_none() {
            self.opened_at = Some(Instant::now());
        }
    }

    fn maybe_request_detailed_stats(&mut self, pet: bool, net: &mut NetworkSession) {
        let now = Instant::now();
        if self
            .last_stats_req
            .is_none_or(|last| now.duration_since(last) >= Duration::from_secs(2))
        {
            self.last_stats_req = Some(now);
            let _ = net.send(build_detailed_stats(pet));
        }
    }
}

pub(super) fn reveal_keyboard_row(
    scroll: &mut ScrollState,
    top: f32,
    height: f32,
    viewport: f32,
    length: f32,
) {
    let offset = scroll.offset;
    if top < offset {
        scroll.set_offset(top);
    } else if top + height > offset + viewport {
        scroll.set_offset((top + height - viewport).min((length - viewport).max(0.0)));
    }
}

fn unified_top_panel(panel: ActivePanel) -> ActivePanel {
    match panel {
        ActivePanel::CharacterStats => ActivePanel::Skills,
        ActivePanel::Equipment => ActivePanel::Inventory,
        panel => panel,
    }
}

/// Panels hosted inside the unified menu window.
pub(super) fn is_unified_panel(panel: ActivePanel) -> bool {
    let panel = unified_top_panel(panel);
    MENU_TABS
        .iter()
        .any(|&(_, destination)| destination == panel)
}

/// Returns `true` when the active panel uses the unified menu.
pub(in crate::render) fn should_use_unified_menu(panel: ActivePanel, classic_menu: bool) -> bool {
    !classic_menu && is_unified_panel(panel)
}

pub(in crate::render) fn menu_bottom(view: UiView) -> f32 {
    MenuLayout::new(view).outer.bottom()
}

#[derive(Clone, Copy, Debug)]
struct MenuLayout {
    outer: Rect,
    close: Rect,
    tabs: [Rect; MENU_TABS.len()],
    left_card: Rect,
    right_card: Rect,
    unit: f32,
}

impl MenuLayout {
    fn new(view: UiView) -> Self {
        // Keep the entire window + integrated [X] close button comfortably inside every viewport (never clipped!).
        let unit = ((view.width - 20.0) / 1100.0)
            .min((view.height - 28.0) / 680.0)
            .min(1.2);
        let w = (1084.0 * unit).min(view.width - 12.0);
        let h = (680.0 * unit).min(view.height - 16.0);
        let x = ((view.width - w) * 0.5).max(6.0);
        let y = ((view.height - h) * 0.5 + 4.0).max(10.0);
        let outer = Rect::new(x, y, w, h);

        let pad = 14.0 * unit;
        let tab_h = 52.0 * unit;
        let tab_gap = 6.0 * unit;
        let close_sz = (52.0 * unit).min(tab_h);
        let close_gap = 17.0 * unit;
        let tabs_total_w = outer.w - pad * 2.0 - close_sz - close_gap;
        let tab_w =
            (tabs_total_w - tab_gap * (MENU_TABS.len() - 1) as f32) / MENU_TABS.len() as f32;
        let tabs = std::array::from_fn(|i| {
            Rect::new(
                outer.x + pad + i as f32 * (tab_w + tab_gap),
                outer.y + 12.0 * unit,
                tab_w,
                tab_h,
            )
        });
        // Integrated top-right [X] button aligned cleanly inside outer frame so it is NEVER clipped!
        let close = Rect::new(
            outer.right() - pad - close_sz,
            outer.y + 12.0 * unit + (tab_h - close_sz) * 0.5,
            close_sz,
            close_sz,
        );

        let body_y = tabs[0].bottom() + 8.0 * unit;
        let body_h = outer.bottom() - body_y - pad;
        let col_gap = 18.0 * unit;
        // Give the interactive right panel slightly more breathing room (54%) while left paperdoll stays spacious (46%).
        let inner_w = outer.w - pad * 2.0 - col_gap;
        let left_w = (inner_w * 0.46).floor();
        let right_w = inner_w - left_w;
        let left_card = Rect::new(outer.x + pad, body_y, left_w, body_h);
        let right_card = Rect::new(left_card.right() + col_gap, body_y, right_w, body_h);

        Self {
            outer,
            close,
            tabs,
            left_card,
            right_card,
            unit,
        }
    }

    fn full_width_card(self) -> Rect {
        Rect::new(
            self.left_card.x,
            self.left_card.y,
            self.right_card.right() - self.left_card.x,
            self.right_card.h,
        )
    }
}

pub(super) fn draw_parchment_box(rect: Rect, radius: f32, border: Color, sheen: Color, fill: Color) {
    let edge = (radius * 0.31).clamp(1.0, 3.0);
    rounded(rect, radius, border);
    let inner = inset(rect, edge);
    rounded(inner, (radius - edge).max(1.0), fill);
    let shine = Rect::new(
        rect.x + edge * 2.5,
        rect.y + edge * 2.2,
        rect.w - edge * 5.0,
        radius * 1.15,
    );
    rounded(shine, shine.h * 0.45, sheen);
    draw_line(
        inner.x + radius,
        inner.bottom() - edge * 0.6,
        inner.right() - radius,
        inner.bottom() - edge * 0.6,
        edge * 0.55,
        Color::from_rgba(118, 78, 29, 55),
    );
}

fn inset(rect: Rect, pad: f32) -> Rect {
    Rect::new(
        rect.x + pad,
        rect.y + pad,
        rect.w - pad * 2.0,
        rect.h - pad * 2.0,
    )
}

fn menu_text(
    ui: &UiController,
    value: &str,
    position: Vec2,
    size: f32,
    max_width: f32,
    headline: bool,
    color: Color,
    align: u8,
) {
    let face = font(ui, headline);
    let natural = width_with_font(value, size, face);
    let fitted = size * (max_width / natural.max(1.0)).min(1.0);
    text_with_font(ui, value, position, fitted, face, color, align);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SlotAnimEffect {
    OrbitSparks,
    DiagonalSheen,
    LightningBorder,
    FlameWave,
    PulseRing,
    PrismShimmer,
    RainbowPrismatic,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SlotVisualStyle {
    pub border: Color,
    pub mid: Color,
    pub bright: Color,
    pub accent: Color,
    pub effect: SlotAnimEffect,
}

impl SlotVisualStyle {
    const fn new(
        border: (u8, u8, u8),
        mid: (u8, u8, u8),
        bright: (u8, u8, u8),
        accent: (u8, u8, u8),
        effect: SlotAnimEffect,
    ) -> Self {
        Self {
            border: Color::from_rgba(border.0, border.1, border.2, 255),
            mid: Color::from_rgba(mid.0, mid.1, mid.2, 255),
            bright: Color::from_rgba(bright.0, bright.1, bright.2, 255),
            accent: Color::from_rgba(accent.0, accent.1, accent.2, 255),
            effect,
        }
    }

    /// Tier 1 (Orange): basic / <20% stat costumes, auras, and accessories.
    pub(super) const fn orange_tier() -> Self {
        Self::new(
            (132, 46, 8),
            (226, 102, 18),
            (255, 174, 72),
            (255, 232, 182),
            SlotAnimEffect::DiagonalSheen,
        )
    }

    /// Tier 2 (Gold): >=20% SD, HP, or KI costumes, auras, and accessories.
    pub(super) const fn gold_tier() -> Self {
        Self::new(
            (148, 102, 8),
            (234, 182, 20),
            (255, 240, 118),
            (255, 254, 212),
            SlotAnimEffect::OrbitSparks,
        )
    }

    /// Tier 3 (Animated 7-color Rainbow): event items (e.g. #1814 Vạn Hồn Phiên) & full 5-piece Activation Sets.
    pub(super) const fn rainbow_prismatic() -> Self {
        Self::new(
            (158, 28, 148),
            (240, 74, 182),
            (116, 242, 255),
            (255, 252, 224),
            SlotAnimEffect::RainbowPrismatic,
        )
    }
}

/// Converts normalized hue `[0, 1)` + saturation/value into an RGB `Color` for smooth 7-color rainbow gradients.
fn rainbow_color(hue_01: f32, sat: f32, val: f32, alpha: f32) -> Color {
    let h = hue_01.rem_euclid(1.0) * 6.0;
    let c = val * sat;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = val - c;
    let (r, g, b) = if h < 1.0 {
        (c, x, 0.0)
    } else if h < 2.0 {
        (x, c, 0.0)
    } else if h < 3.0 {
        (0.0, c, x)
    } else if h < 4.0 {
        (0.0, x, c)
    } else if h < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    Color::new(r + m, g + m, b + m, alpha)
}

/// Evaluates an organic 2D liquid mesh gradient (6 drifting Gaussian color clouds:
/// hot magenta, electric cyan, royal cobalt blue, sunset crimson, warm gold-amber, and soft lavender pearl).
fn sample_liquid_rainbow(u: f32, v: f32, time: f32, phase: f32, brightness_mul: f32, alpha: f32) -> Color {
    let t = time * 0.72 + phase;
    let blobs: [(f32, f32, f32, f32, f32, f32); 6] = [
        // (cx, cy, r, g, b, inv_sigma2)
        (
            0.56 + 0.24 * t.cos(),
            0.44 + 0.22 * (t * 0.85).sin(),
            1.00,
            0.08,
            0.74,
            3.8, // Hot Magenta-Pink
        ),
        (
            0.16 + 0.20 * (t * 0.90 + 1.1).sin(),
            0.58 + 0.24 * (t * 0.75).cos(),
            0.04,
            0.90,
            1.00,
            4.2, // Electric Cyan-Aqua
        ),
        (
            0.84 + 0.16 * (t * 0.80 + 2.2).cos(),
            0.16 + 0.18 * (t * 0.95 + 0.6).sin(),
            0.10,
            0.22,
            0.94,
            3.8, // Deep Royal Cobalt Blue
        ),
        (
            0.14 + 0.22 * (t * 0.70 + 3.6).cos(),
            0.14 + 0.20 * (t * 0.85 + 2.4).sin(),
            1.00,
            0.10,
            0.20,
            4.5, // Sunset Crimson Red
        ),
        (
            0.62 + 0.24 * (t * 0.80 + 4.4).sin(),
            0.88 + 0.14 * (t * 0.90 + 1.8).cos(),
            1.00,
            0.76,
            0.06,
            4.2, // Warm Golden-Amber
        ),
        (
            0.40 + 0.20 * (t * 0.65 + 5.1).cos(),
            0.62 + 0.18 * (t * 0.70 + 3.0).sin(),
            0.98,
            0.76,
            1.00,
            5.6, // Soft Lavender-Pearl mist bridge
        ),
    ];

    let mut r_sum = 0.0_f32;
    let mut g_sum = 0.0_f32;
    let mut b_sum = 0.0_f32;
    let mut w_sum = 1e-4_f32;
    for (bx, by, br, bg, bb, inv_s2) in blobs {
        let dx = u - bx;
        let dy = v - by;
        let w = (-(dx * dx + dy * dy) * inv_s2).exp();
        r_sum += br * w;
        g_sum += bg * w;
        b_sum += bb * w;
        w_sum += w;
    }
    Color::new(
        (r_sum / w_sum * brightness_mul).clamp(0.0, 1.0),
        (g_sum / w_sum * brightness_mul).clamp(0.0, 1.0),
        (b_sum / w_sum * brightness_mul).clamp(0.0, 1.0),
        alpha,
    )
}

/// Projects a point inside `rect` onto a smooth rounded-rectangle boundary of corner radius `r`.
fn clamp_to_rounded_rect(px: f32, py: f32, rect: Rect, r: f32) -> (f32, f32) {
    let r = r.min(rect.w * 0.5).min(rect.h * 0.5).max(0.0);
    if r <= 0.0 {
        return (px, py);
    }
    let min_x = rect.x + r;
    let max_x = rect.right() - r;
    let min_y = rect.y + r;
    let max_y = rect.bottom() - r;
    let cx = px.clamp(min_x, max_x);
    let cy = py.clamp(min_y, max_y);
    let dx = px - cx;
    let dy = py - cy;
    let dist_sq = dx * dx + dy * dy;
    if dist_sq > r * r {
        let scale = r / dist_sq.sqrt();
        (cx + dx * scale, cy + dy * scale)
    } else {
        (px, py)
    }
}

/// Draws a single-pass non-overlapping solid rounded rectangle (eliminates dark alpha corner overlap dots).
fn draw_rounded_solid_mesh(rect: Rect, radius: f32, color: Color) {
    let r = radius.min(rect.w * 0.5).min(rect.h * 0.5).max(0.0);
    if rect.w <= 0.5 || rect.h <= 0.5 {
        return;
    }
    let segs = 6usize;
    let mut vertices = Vec::with_capacity(1 + 4 * (segs + 1));
    let cx = rect.center().x;
    let cy = rect.center().y;
    vertices.push(Vertex::new(cx, cy, 0.0, 0.5, 0.5, color));

    let corners = [
        (rect.right() - r, rect.y + r, -std::f32::consts::FRAC_PI_2, 0.0_f32),
        (rect.right() - r, rect.bottom() - r, 0.0_f32, std::f32::consts::FRAC_PI_2),
        (rect.x + r, rect.bottom() - r, std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (rect.x + r, rect.y + r, std::f32::consts::PI, std::f32::consts::PI * 1.5),
    ];
    for (ccx, ccy, a0, a1) in corners {
        for s in 0..=segs {
            let a = a0 + (a1 - a0) * (s as f32 / segs as f32);
            vertices.push(Vertex::new(ccx + a.cos() * r, ccy + a.sin() * r, 0.0, 0.0, 0.0, color));
        }
    }
    let ring = (vertices.len() - 1) as u16;
    let mut indices = Vec::with_capacity(usize::from(ring) * 3);
    for i in 0..ring {
        let next = if i + 1 < ring { i + 2 } else { 1 };
        indices.push(0);
        indices.push(i + 1);
        indices.push(next);
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

/// Draws a silky-smooth 2D organic multi-color liquid mesh gradient clipped cleanly to a rounded rect.
fn draw_liquid_rainbow_mesh(
    rect: Rect,
    radius: f32,
    time: f32,
    phase: f32,
    brightness_mul: f32,
    alpha: f32,
) {
    if rect.w <= 1.0 || rect.h <= 1.0 {
        return;
    }
    const COLS: usize = 12;
    const ROWS: usize = 9;
    let stride = COLS + 1;
    let mut vertices = Vec::with_capacity((COLS + 1) * (ROWS + 1));
    for row in 0..=ROWS {
        let v = row as f32 / ROWS as f32;
        let raw_y = rect.y + v * rect.h;
        for col in 0..=COLS {
            let u = col as f32 / COLS as f32;
            let raw_x = rect.x + u * rect.w;
            let (px, py) = clamp_to_rounded_rect(raw_x, raw_y, rect, radius);
            let nu = ((px - rect.x) / rect.w).clamp(0.0, 1.0);
            let nv = ((py - rect.y) / rect.h).clamp(0.0, 1.0);
            let color = sample_liquid_rainbow(nu, nv, time, phase, brightness_mul, alpha);
            vertices.push(Vertex::new(px, py, 0.0, nu, nv, color));
        }
    }
    let mut indices = Vec::with_capacity(COLS * ROWS * 6);
    for row in 0..ROWS {
        for col in 0..COLS {
            let tl = (row * stride + col) as u16;
            let tr = tl + 1;
            let bl = ((row + 1) * stride + col) as u16;
            let br = bl + 1;
            indices.push(tl);
            indices.push(tr);
            indices.push(br);
            indices.push(tl);
            indices.push(br);
            indices.push(bl);
        }
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

/// Unique color palette + live animation effect for each of the 21 Activation Sets.
fn activation_set_style(option_id: u16) -> Option<SlotVisualStyle> {
    match option_id {
        // 1. Songoku (129, 141) — Solar Kamehameha Flame Orange-Gold
        129 | 141 => Some(SlotVisualStyle::new(
            (138, 42, 6),
            (236, 98, 18),
            (255, 194, 72),
            (255, 242, 168),
            SlotAnimEffect::FlameWave,
        )),
        // 2. Thiên Xin Hăng (127, 139) — Solar Flare Brilliant Gold
        127 | 139 => Some(SlotVisualStyle::new(
            (138, 98, 8),
            (226, 178, 22),
            (255, 240, 118),
            (255, 254, 214),
            SlotAnimEffect::OrbitSparks,
        )),
        // 3. Kirin / Krillin (128, 140) — Aqua Spirit Bomb Cyan
        128 | 140 => Some(SlotVisualStyle::new(
            (8, 88, 118),
            (18, 168, 208),
            (108, 240, 255),
            (218, 252, 255),
            SlotAnimEffect::PulseRing,
        )),
        // 4. Picolo (130, 142) — Namek Emerald Green
        130 | 142 => Some(SlotVisualStyle::new(
            (16, 94, 34),
            (36, 168, 66),
            (122, 238, 142),
            (214, 255, 220),
            SlotAnimEffect::OrbitSparks,
        )),
        // 5. Ốc Tiêu (131, 143) — Jade Mint Teal
        131 | 143 => Some(SlotVisualStyle::new(
            (10, 92, 84),
            (22, 166, 148),
            (104, 240, 218),
            (214, 255, 248),
            SlotAnimEffect::DiagonalSheen,
        )),
        // 6. Pikkoro Daimao (132, 144) — Dark Demon Lime-Moss
        132 | 144 => Some(SlotVisualStyle::new(
            (46, 78, 14),
            (98, 148, 28),
            (184, 236, 84),
            (236, 255, 168),
            SlotAnimEffect::PulseRing,
        )),
        // 7. Kakarot (133, 136) — SSJ Blue Electric Royal Blue
        133 | 136 => Some(SlotVisualStyle::new(
            (12, 52, 142),
            (26, 110, 238),
            (114, 194, 255),
            (216, 244, 255),
            SlotAnimEffect::LightningBorder,
        )),
        // 8. Cadic / Vegeta (134, 137) — Royal Indigo Violet
        134 | 137 => Some(SlotVisualStyle::new(
            (42, 26, 128),
            (84, 58, 214),
            (164, 144, 255),
            (230, 222, 255),
            SlotAnimEffect::OrbitSparks,
        )),
        // 9. Nappa (135, 138) — Warrior Bronze Copper
        135 | 138 => Some(SlotVisualStyle::new(
            (108, 56, 18),
            (186, 108, 42),
            (244, 182, 114),
            (255, 234, 198),
            SlotAnimEffect::DiagonalSheen,
        )),
        // 10. Yamcha / Kaioken (250, 253) — Blazing Kaioken Red
        250 | 253 => Some(SlotVisualStyle::new(
            (134, 14, 24),
            (226, 36, 48),
            (255, 122, 124),
            (255, 226, 196),
            SlotAnimEffect::FlameWave,
        )),
        // 11. Slug (251, 254) — Deep Abyssal Forest Teal
        251 | 254 => Some(SlotVisualStyle::new(
            (12, 74, 72),
            (26, 134, 124),
            (92, 216, 196),
            (196, 252, 238),
            SlotAnimEffect::PulseRing,
        )),
        // 12. Broly (252, 255) — Legendary Super Saiyan Neon Green
        252 | 255 => Some(SlotVisualStyle::new(
            (32, 112, 12),
            (86, 206, 24),
            (188, 255, 92),
            (242, 255, 198),
            SlotAnimEffect::LightningBorder,
        )),
        // 13. Nail (237..=240) — Glacier Ice Azure
        237..=240 => Some(SlotVisualStyle::new(
            (24, 88, 138),
            (62, 164, 228),
            (168, 230, 255),
            (240, 252, 255),
            SlotAnimEffect::DiagonalSheen,
        )),
        // 14. Cadic M / Majin (241..=244) — Majin Electric Magenta-Pink
        241..=244 => Some(SlotVisualStyle::new(
            (128, 14, 92),
            (218, 38, 158),
            (255, 136, 218),
            (255, 226, 248),
            SlotAnimEffect::LightningBorder,
        )),
        // 15. Thần Vũ Trụ Kaio (245..=248) — Celestial Starlight Blue-Gold
        245..=248 => Some(SlotVisualStyle::new(
            (18, 62, 134),
            (46, 124, 226),
            (255, 218, 96),
            (178, 232, 255),
            SlotAnimEffect::PrismShimmer,
        )),
        // 16. Gôhan (233, 234) — Fortune Golden Sun
        233 | 234 => Some(SlotVisualStyle::new(
            (146, 102, 12),
            (242, 188, 28),
            (255, 238, 126),
            (255, 252, 212),
            SlotAnimEffect::OrbitSparks,
        )),
        // 17. Goten (263, 264) — Sakura Coral Rose
        263 | 264 => Some(SlotVisualStyle::new(
            (148, 38, 72),
            (236, 92, 136),
            (255, 178, 202),
            (255, 236, 242),
            SlotAnimEffect::DiagonalSheen,
        )),
        // 18. Frieza (265, 266) — Imperial Amethyst Platinum
        265 | 266 => Some(SlotVisualStyle::new(
            (84, 34, 122),
            (152, 76, 204),
            (226, 214, 244),
            (248, 244, 255),
            SlotAnimEffect::PulseRing,
        )),
        // 19. Cumber (267, 268) — Evil Saiyan Obsidian-Crimson
        267 | 268 => Some(SlotVisualStyle::new(
            (64, 8, 16),
            (158, 16, 32),
            (255, 76, 76),
            (255, 188, 136),
            SlotAnimEffect::FlameWave,
        )),
        // 20. Thần Hủy Diệt Champa (269..=272) — Champa Plum-Violet
        269..=272 => Some(SlotVisualStyle::new(
            (102, 22, 118),
            (178, 48, 194),
            (244, 136, 255),
            (255, 218, 122),
            SlotAnimEffect::OrbitSparks,
        )),
        // 21. Thần Hủy Diệt Beerus (273..=276) — Hakai Divine Red-Gold-Purple Prism
        273..=276 => Some(SlotVisualStyle::new(
            (118, 22, 188),
            (224, 34, 62),
            (255, 216, 76),
            (232, 148, 255),
            SlotAnimEffect::PrismShimmer,
        )),
        _ => None,
    }
}

pub(super) fn activation_set_item_style(item: &ItemEntry) -> Option<SlotVisualStyle> {
    item.options
        .iter()
        .find_map(|option| activation_set_style(option.option_id))
}

fn equipped_activation_set_entry(equipment: &[Option<ItemEntry>]) -> Option<(u16, SlotVisualStyle)> {
    let pieces = equipment.get(..5)?;
    pieces[0]
        .as_ref()?
        .options
        .iter()
        .filter_map(|option| activation_set_style(option.option_id).map(|style| (option.option_id, style)))
        .find(|(_, style)| {
            pieces[1..].iter().all(|piece| {
                piece.as_ref().is_some_and(|piece| {
                    piece
                        .options
                        .iter()
                        .any(|option| activation_set_style(option.option_id) == Some(*style))
                })
            })
        })
}

fn equipped_activation_style(equipment: &[Option<ItemEntry>]) -> Option<SlotVisualStyle> {
    equipped_activation_set_entry(equipment).map(|(_, style)| style)
}

#[must_use]
pub(super) fn has_full_activation_set(equipment: &[Option<ItemEntry>]) -> bool {
    equipped_activation_style(equipment).is_some()
}

/// Counts how many equipped main-gear pieces (`slots 0..5`) belong to the same Activation Set
/// as `option_id`. Returns `0` if `option_id` is not an Activation Set option.
#[must_use]
pub(super) fn count_equipped_activation_set_pieces(
    equipment: &[Option<ItemEntry>],
    option_id: u16,
) -> usize {
    let Some(target_style) = activation_set_style(option_id) else {
        return 0;
    };
    equipment
        .iter()
        .take(5)
        .flatten()
        .filter(|piece| {
            piece
                .options
                .iter()
                .any(|opt| activation_set_style(opt.option_id) == Some(target_style))
        })
        .count()
}

fn color_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a.clamp(0.0, 1.0))
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn draw_four_point_star(center: Vec2, radius: f32, color: Color) {
    if radius <= 0.3 || color.a <= 0.01 {
        return;
    }
    let inner = (radius * 0.26).max(0.45);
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

fn draw_ellipse_radial_pool(
    center: Vec2,
    rx: f32,
    ry: f32,
    inner_color: Color,
    mid_color: Color,
    outer_color: Color,
) {
    const SEGS: usize = 28;
    let mut vertices = Vec::with_capacity(1 + SEGS * 2);
    vertices.push(Vertex::new(center.x, center.y, 0.0, 0.5, 0.5, inner_color));
    for i in 0..SEGS {
        let a = std::f32::consts::TAU * (i as f32 / SEGS as f32);
        let (ca, sa) = (a.cos(), a.sin());
        vertices.push(Vertex::new(
            center.x + ca * rx * 0.62,
            center.y + sa * ry * 0.62,
            0.0,
            0.5,
            0.5,
            mid_color,
        ));
    }
    for i in 0..SEGS {
        let a = std::f32::consts::TAU * (i as f32 / SEGS as f32);
        let (ca, sa) = (a.cos(), a.sin());
        vertices.push(Vertex::new(
            center.x + ca * rx * 1.18,
            center.y + sa * ry * 1.18,
            0.0,
            0.5,
            0.5,
            outer_color,
        ));
    }
    let mut indices = Vec::with_capacity(SEGS * 9);
    for i in 0..SEGS {
        let next = (i + 1) % SEGS;
        let m0 = (1 + i) as u16;
        let m1 = (1 + next) as u16;
        let o0 = (1 + SEGS + i) as u16;
        let o1 = (1 + SEGS + next) as u16;
        indices.extend_from_slice(&[0, m0, m1, m0, o0, o1, m0, o1, m1]);
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

fn draw_ellipse_ring_band(
    center: Vec2,
    rx_inner: f32,
    ry_inner: f32,
    rx_outer: f32,
    ry_outer: f32,
    base_color: Color,
    highlight_color: Color,
    wave_phase: f32,
    alpha: f32,
) {
    const SEGS: usize = 36;
    let mut vertices = Vec::with_capacity(SEGS * 2);
    for i in 0..SEGS {
        let a = std::f32::consts::TAU * (i as f32 / SEGS as f32);
        let (ca, sa) = (a.cos(), a.sin());
        let wave = ((a * 2.0 - wave_phase).sin() * 0.5 + 0.5).powf(2.0);
        let col = color_alpha(mix_color(base_color, highlight_color, wave), alpha);
        vertices.push(Vertex::new(
            center.x + ca * rx_inner,
            center.y + sa * ry_inner,
            0.0,
            0.0,
            0.0,
            col,
        ));
        vertices.push(Vertex::new(
            center.x + ca * rx_outer,
            center.y + sa * ry_outer,
            0.0,
            1.0,
            0.0,
            col,
        ));
    }
    let mut indices = Vec::with_capacity(SEGS * 6);
    for i in 0..SEGS {
        let next = (i + 1) % SEGS;
        let i0 = (i * 2) as u16;
        let o0 = i0 + 1;
        let i1 = (next * 2) as u16;
        let o1 = i1 + 1;
        indices.extend_from_slice(&[i0, o0, o1, i0, o1, i1]);
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

/// Draws the 2-layer 3D Activation Set (Set Kích Hoạt) underfoot arcane Ki circle.
/// - `behind == true`: ground aura pool, double glowing rings, rotating sacred hexagram,
///   counter-spinning rune dashes, and back-half orbiting comets / set effects.
/// - `behind == false`: foreground wrapping rim arc + front-half comets / flames / lightning / shards.
pub(in crate::render) fn draw_equipped_activation_glow(
    equipment: &[Option<ItemEntry>],
    feet: Vec2,
    scale: f32,
    tick: u64,
    behind: bool,
) {
    let Some((option_id, style)) = equipped_activation_set_entry(equipment) else {
        return;
    };
    let time = (tick % 14_400) as f32 * 0.045;
    let pulse = (time * 1.9).sin() * 0.5 + 0.5;
    let center = feet + vec2(0.0, 1.0 * scale);
    let rx = (28.0 + 1.8 * pulse) * scale;
    let ry = (8.8 + 0.5 * pulse) * scale;

    let (dark_c, mid_c, bright_c, accent_c) = if style.effect == SlotAnimEffect::RainbowPrismatic {
        (
            rainbow_color(time * 0.12, 0.85, 0.55, 1.0),
            rainbow_color(time * 0.12 + 0.15, 0.85, 0.88, 1.0),
            rainbow_color(time * 0.12 + 0.35, 0.78, 1.0, 1.0),
            rainbow_color(time * 0.12 + 0.55, 0.45, 1.0, 1.0),
        )
    } else {
        (style.border, style.mid, style.bright, style.accent)
    };

    if behind {
        // 1. Soft atmospheric radial energy pool under the character's feet
        draw_ellipse_radial_pool(
            center,
            rx,
            ry,
            color_alpha(mid_c, 0.34 + 0.12 * pulse),
            color_alpha(bright_c, 0.22 + 0.08 * pulse),
            color_alpha(dark_c, 0.0),
        );

        // 2. Outer soft glow halo + crisp pulsing perimeter energy ring
        draw_ellipse_ring_band(
            center,
            rx * 0.90,
            ry * 0.88,
            rx * 1.12,
            ry * 1.12,
            dark_c,
            mid_c,
            time * 1.6,
            0.34 + 0.10 * pulse,
        );
        draw_ellipse_ring_band(
            center,
            rx * 0.95,
            ry * 0.93,
            rx * 1.03,
            ry * 1.04,
            bright_c,
            accent_c,
            time * 2.2,
            0.84 + 0.14 * pulse,
        );

        // 3. Rotating 6-point Sacred Hexagram Sigil flat on the ground plane
        let hex_spin = time * 0.45;
        let hex_rx = rx * 0.85;
        let hex_ry = ry * 0.85;
        for tri in 0..2 {
            let offset = hex_spin + (tri as f32) * std::f32::consts::FRAC_PI_3;
            let mut pts = [Vec2::ZERO; 3];
            for k in 0..3 {
                let a = offset + (k as f32) * (std::f32::consts::TAU / 3.0);
                pts[k] = center + vec2(a.cos() * hex_rx, a.sin() * hex_ry);
            }
            for k in 0..3 {
                let p0 = pts[k];
                let p1 = pts[(k + 1) % 3];
                draw_line(
                    p0.x,
                    p0.y,
                    p1.x,
                    p1.y,
                    2.1 * scale,
                    color_alpha(mid_c, 0.36 + 0.12 * pulse),
                );
                draw_line(
                    p0.x,
                    p0.y,
                    p1.x,
                    p1.y,
                    0.95 * scale,
                    color_alpha(bright_c, 0.78),
                );
            }
            // Small glowing diamond rune node at each hexagram vertex
            for p in pts {
                draw_four_point_star(p, (2.1 + 0.6 * pulse) * scale, color_alpha(accent_c, 0.92));
            }
        }

        // 4. Counter-rotating inner dashed arcane rune ring (12 segments)
        let rune_spin = -time * 0.78;
        let in_rx = rx * 0.60;
        let in_ry = ry * 0.60;
        const RUNES: usize = 12;
        for i in 0..RUNES {
            let a0 = rune_spin + std::f32::consts::TAU * (i as f32 / RUNES as f32);
            let a1 = a0 + 0.28;
            let p0 = center + vec2(a0.cos() * in_rx, a0.sin() * in_ry);
            let p1 = center + vec2(a1.cos() * in_rx, a1.sin() * in_ry);
            let col = if i % 2 == 0 { accent_c } else { bright_c };
            draw_line(p0.x, p0.y, p1.x, p1.y, 1.35 * scale, color_alpha(col, 0.76));
        }

        // 5. Extra expanding Ki ripple shockwaves for PulseRing sets (grounded behind feet)
        if style.effect == SlotAnimEffect::PulseRing {
            for wave in 0..2 {
                let prog = (time * 0.42 + wave as f32 * 0.5).fract();
                let w_mul = 0.58 + prog * 0.88;
                let w_alpha = (1.0 - prog).powf(1.4) * 0.72;
                draw_ellipse_lines(
                    center.x,
                    center.y,
                    rx * w_mul,
                    ry * w_mul,
                    0.0,
                    (1.8 - prog * 1.1).max(0.6) * scale,
                    color_alpha(bright_c, w_alpha),
                );
            }
        }
    } else {
        // Foreground wrapping lip (bottom arc 0..PI) so the character visibly stands INSIDE the circle!
        const ARC_SEGS: usize = 18;
        let start_a = 0.10_f32;
        let end_a = std::f32::consts::PI - 0.10_f32;
        for i in 0..ARC_SEGS {
            let t0 = i as f32 / ARC_SEGS as f32;
            let t1 = (i + 1) as f32 / ARC_SEGS as f32;
            let a0 = start_a + (end_a - start_a) * t0;
            let a1 = start_a + (end_a - start_a) * t1;
            let edge_fade = (t0.min(1.0 - t0) * 5.0).clamp(0.0, 1.0);
            let p0 = center + vec2(a0.cos() * rx, a0.sin() * ry);
            let p1 = center + vec2(a1.cos() * rx, a1.sin() * ry);
            draw_line(
                p0.x,
                p0.y,
                p1.x,
                p1.y,
                2.8 * scale,
                color_alpha(mid_c, 0.36 * edge_fade),
            );
            draw_line(
                p0.x,
                p0.y,
                p1.x,
                p1.y,
                1.25 * scale,
                color_alpha(accent_c, (0.78 + 0.18 * pulse) * edge_fade),
            );
        }
    }

    // 6. Depth-sorted 3 orbiting radiant Ki comets with curved fading trails
    for orb in 0..3 {
        let base_a = time * 1.55 + orb as f32 * (std::f32::consts::TAU / 3.0);
        let head_in_front = base_a.sin() >= 0.0;
        if head_in_front == !behind {
            let orb_rx = rx * 1.04;
            let orb_ry = ry * 1.04;
            let head = center + vec2(base_a.cos() * orb_rx, base_a.sin() * orb_ry);
            // Multi-segment tapered comet trail behind head
            let mut prev = head;
            for seg in 1..=6 {
                let ta = base_a - seg as f32 * 0.13;
                let curr = center + vec2(ta.cos() * orb_rx, ta.sin() * orb_ry);
                let frac = 1.0 - seg as f32 / 7.0;
                draw_line(
                    prev.x,
                    prev.y,
                    curr.x,
                    curr.y,
                    (2.3 * frac).max(0.5) * scale,
                    color_alpha(bright_c, frac * 0.78),
                );
                prev = curr;
            }
            // Comet head glow + crisp 4-point star flare
            draw_circle(head.x, head.y, 3.1 * scale, color_alpha(mid_c, 0.42));
            draw_circle(head.x, head.y, 1.55 * scale, color_alpha(accent_c, 0.96));
            draw_four_point_star(
                head,
                (3.4 + 0.9 * (time * 3.0 + orb as f32).sin().abs()) * scale,
                color_alpha(accent_c, 0.94),
            );
        }
    }

    // 7. Depth-sorted set-specific signature animation (Flame / Lightning / Prism / Sparks / Blades)
    match style.effect {
        SlotAnimEffect::FlameWave => {
            // 6 rising flickering Ki flame tongues around the ring perimeter
            for i in 0..6 {
                let a = time * 0.55 + i as f32 * (std::f32::consts::TAU / 6.0);
                if (a.sin() >= 0.0) != !behind {
                    continue;
                }
                let phase = (time * 0.62 + i as f32 * 0.29).fract();
                let base = center + vec2(a.cos() * rx * 0.94, a.sin() * ry * 0.94);
                let height = (11.0 + 13.0 * (phase * std::f32::consts::PI).sin()) * scale;
                let sway = (time * 4.2 + i as f32 * 1.7).sin() * 2.8 * scale;
                let half_w = (2.6 * (1.0 - phase * 0.45)) * scale;
                let alpha = (1.0 - phase).clamp(0.0, 1.0) * 0.82;
                let tip = vec2(base.x + sway, base.y - height);
                draw_triangle(
                    vec2(base.x - half_w, base.y),
                    vec2(base.x + half_w, base.y),
                    tip,
                    color_alpha(mid_c, alpha * 0.75),
                );
                draw_triangle(
                    vec2(base.x - half_w * 0.52, base.y),
                    vec2(base.x + half_w * 0.52, base.y),
                    vec2(base.x + sway * 0.7, base.y - height * 0.68),
                    color_alpha(accent_c, alpha * 0.92),
                );
            }
        }
        SlotAnimEffect::LightningBorder => {
            // 4 jagged electric Ki arcs snapping up from the ring
            let step_tick = tick / 4;
            for i in 0..4 {
                let a = (step_tick as f32 * 0.73 + i as f32 * 1.57).rem_euclid(std::f32::consts::TAU);
                if (a.sin() >= 0.0) != !behind {
                    continue;
                }
                let p0 = center + vec2(a.cos() * rx * 0.98, a.sin() * ry * 0.98);
                let h = (14.0 + ((step_tick as usize + i * 7) % 10) as f32) * scale;
                let zig1 = if (step_tick as usize + i) % 2 == 0 { 3.5 } else { -3.5 } * scale;
                let zig2 = -zig1 * 0.85;
                let p1 = vec2(p0.x + zig1, p0.y - h * 0.35);
                let p2 = vec2(p0.x + zig2, p0.y - h * 0.72);
                let p3 = vec2(p0.x + zig1 * 0.4, p0.y - h);
                for (u, v) in [(p0, p1), (p1, p2), (p2, p3)] {
                    draw_line(u.x, u.y, v.x, v.y, 2.5 * scale, color_alpha(bright_c, 0.52));
                    draw_line(u.x, u.y, v.x, v.y, 1.05 * scale, color_alpha(accent_c, 0.96));
                }
            }
        }
        SlotAnimEffect::PrismShimmer => {
            // 6 levitating divine crystal diamond shards orbiting & bobbing
            for i in 0..6 {
                let a = -time * 0.95 + i as f32 * (std::f32::consts::TAU / 6.0);
                if (a.sin() >= 0.0) != !behind {
                    continue;
                }
                let bob = (time * 2.6 + i as f32 * 1.1).sin() * 3.2 * scale;
                let pos = center + vec2(a.cos() * rx * 1.08, a.sin() * ry * 1.08 - 6.5 * scale + bob);
                let sh_h = 4.6 * scale;
                let sh_w = 2.1 * scale;
                let top = vec2(pos.x, pos.y - sh_h);
                let bot = vec2(pos.x, pos.y + sh_h);
                let lft = vec2(pos.x - sh_w, pos.y);
                let rgt = vec2(pos.x + sh_w, pos.y);
                draw_triangle(top, lft, bot, color_alpha(bright_c, 0.88));
                draw_triangle(top, bot, rgt, color_alpha(accent_c, 0.92));
                draw_line(pos.x, pos.y + sh_h, pos.x, pos.y + sh_h + 4.5 * scale, 0.9 * scale, color_alpha(mid_c, 0.42));
            }
        }
        SlotAnimEffect::DiagonalSheen => {
            // 4 crystal energy blades + rising diamond motes
            for i in 0..4 {
                let a = time * 1.15 + i as f32 * std::f32::consts::FRAC_PI_2;
                if (a.sin() >= 0.0) != !behind {
                    continue;
                }
                let rise = (time * 0.45 + i as f32 * 0.25).fract();
                let pos = center + vec2(a.cos() * rx * 0.96, a.sin() * ry * 0.96 - rise * 18.0 * scale);
                let alpha = (1.0 - rise) * 0.90;
                draw_four_point_star(pos, (2.2 + (1.0 - rise) * 2.0) * scale, color_alpha(accent_c, alpha));
                draw_line(
                    pos.x,
                    pos.y + 1.0 * scale,
                    pos.x,
                    pos.y + 7.5 * scale,
                    1.1 * scale,
                    color_alpha(bright_c, alpha * 0.58),
                );
            }
        }
        SlotAnimEffect::OrbitSparks | SlotAnimEffect::PulseRing | SlotAnimEffect::RainbowPrismatic => {
            // 8 graceful spiraling 4-point energy stars rising upward
            for spark in 0..8 {
                let a = time * 0.92 + std::f32::consts::TAU * (spark as f32 / 8.0);
                if (a.sin() >= 0.0) != !behind {
                    continue;
                }
                let rise = (time * 0.36 + spark as f32 / 8.0).fract();
                let pos = center + vec2(
                    a.cos() * rx * (0.98 - rise * 0.16),
                    a.sin() * ry * (0.98 - rise * 0.16) - rise * 20.0 * scale,
                );
                let col = if style.effect == SlotAnimEffect::RainbowPrismatic {
                    rainbow_color(time * 0.20 + spark as f32 / 8.0, 0.72, 1.0, (1.0 - rise) * 0.95)
                } else {
                    color_alpha(if spark % 2 == 0 { accent_c } else { bright_c }, (1.0 - rise) * 0.95)
                };
                draw_four_point_star(pos, (1.6 + (1.0 - rise) * 2.4) * scale, col);
            }
        }
    }

    // 8. 4-legged 2-layer 3D Anime Spirit Dragon colored per Activation Set (21 palettes, Beerus Red-Gold-Purple)
    crate::render::skh_dragon::draw_skh_spirit_dragon(feet, scale, behind, option_id);
}

/// Explicit special event item IDs that always receive the animated 7-color Rainbow frame.
const EVENT_RAINBOW_ITEM_IDS: &[i16] = &[
    1814, // Đeo lưng Vạn Hồn Phiên (Sự kiện)
    1816, // Cải trang Goku Cầu Vồng
    1817, // Cải trang Luffy Gear 4
];

#[must_use]
pub(super) fn is_event_rainbow_item(item: &ItemEntry) -> bool {
    EVENT_RAINBOW_ITEM_IDS.contains(&item.template_id)
        || item
            .options
            .iter()
            .any(|opt| matches!(opt.option_id, 164 | 174))
}

#[must_use]
fn max_primary_stat_percent(item: &ItemEntry) -> u16 {
    item.options
        .iter()
        .filter(|opt| matches!(opt.option_id, 50 | 77 | 103 | 147))
        .map(|opt| opt.param)
        .max()
        .unwrap_or(0)
}

#[must_use]
pub(super) fn is_tiered_cosmetic_or_accessory_type(item_type: i8) -> bool {
    matches!(item_type, 5 | 11 | 21 | 23 | 24 | 32 | 67..=72 | 74 | 75 | 80)
}

/// 3-tier slot frame for costumes, auras, back accessories, pets, mounts, and special accessories:
/// 1. Event items (e.g. `#1814 Vạn Hồn Phiên`, opt 174/164) -> Animated 7-color Rainbow
/// 2. >=20% SD / HP / KI -> Gold
/// 3. <20% (basic) -> Orange
#[must_use]
pub(super) fn accessory_tier_style(item: &ItemEntry) -> SlotVisualStyle {
    if is_event_rainbow_item(item) {
        SlotVisualStyle::rainbow_prismatic()
    } else if max_primary_stat_percent(item) >= 20 {
        SlotVisualStyle::gold_tier()
    } else {
        SlotVisualStyle::orange_tier()
    }
}

/// Resolves the slot background for equipped items on paperdoll / equipment lists:
/// - Slots 0..=4: full 5-piece matching Activation Set -> animated 7-color Rainbow;
///   partial Activation Set piece -> that set's individual color; normal gear -> clean white.
/// - Slots 5..=13 (Cải trang, Giáp, Pet, Hào quang/Đeo lưng, Ván bay, Danh hiệu...):
///   3-tier style (Orange <20%, Gold >=20% SD/HP/KI, Animated 7-color Rainbow for Event items).
#[must_use]
pub(super) fn equipped_slot_style(
    slot: usize,
    item: &ItemEntry,
    full_activation_set: bool,
) -> Option<SlotVisualStyle> {
    if slot < 5 {
        if full_activation_set {
            Some(SlotVisualStyle::rainbow_prismatic())
        } else {
            activation_set_item_style(item)
        }
    } else {
        Some(accessory_tier_style(item))
    }
}

/// Adds tiered crystal frames for VIP / cosmetic / event items in storage views.
pub(super) fn vip_item_style(state: &GameState, item: &ItemEntry) -> Option<SlotVisualStyle> {
    if let Some(style) = activation_set_item_style(item) {
        return Some(style);
    }
    if is_event_rainbow_item(item) {
        return Some(SlotVisualStyle::rainbow_prismatic());
    }
    if state
        .item_templates
        .get(&item.template_id)
        .is_some_and(|tpl| is_tiered_cosmetic_or_accessory_type(tpl.item_type))
    {
        return Some(accessory_tier_style(item));
    }

    let mut tier: u8 = 0; // 0 = normal white, 1..=5 = VIP crystal tiers
    for opt in &item.options {
        match opt.option_id {
            41 => {
                tier = tier.max(match opt.param {
                    1 => 1,
                    2 => 2,
                    3 => 3,
                    p if p >= 4 => 5,
                    _ => 0,
                });
            }
            72 => {
                tier = tier.max(match opt.param {
                    4..=6 => 1,
                    7..=9 => 2,
                    10..=11 => 3,
                    12..=13 => 4,
                    p if p >= 14 => 5,
                    _ => 0,
                });
            }
            107 => {
                tier = tier.max(match opt.param {
                    3..=4 => 2,
                    5..=6 => 3,
                    7 => 4,
                    p if p >= 8 => 5,
                    _ => 0,
                });
            }
            34..=36 => tier = tier.max(3),
            21 => {
                tier = tier.max(match opt.param {
                    15..=39 => 3,
                    40..=79 => 4,
                    p if p >= 80 => 5,
                    _ => 0,
                });
            }
            _ => {}
        }
    }

    if let Some(tpl) = state.item_templates.get(&item.template_id) {
        if matches!(tpl.item_type, 21 | 23 | 24 | 32 | 72 | 74 | 75) {
            tier = tier.max(3);
        }
    }

    match tier {
        1 => Some(SlotVisualStyle::new(
            (24, 102, 22),
            (48, 174, 42),
            (132, 238, 92),
            (220, 255, 198),
            SlotAnimEffect::DiagonalSheen,
        )),
        2 => Some(SlotVisualStyle::new(
            (16, 68, 138),
            (28, 128, 224),
            (104, 198, 255),
            (218, 246, 255),
            SlotAnimEffect::PulseRing,
        )),
        3 => Some(SlotVisualStyle::new(
            (118, 42, 6),
            (224, 102, 18),
            (255, 174, 62),
            (255, 240, 178),
            SlotAnimEffect::OrbitSparks,
        )),
        4 => Some(SlotVisualStyle::new(
            (82, 22, 124),
            (146, 46, 206),
            (210, 114, 255),
            (244, 216, 255),
            SlotAnimEffect::OrbitSparks,
        )),
        5 => Some(SlotVisualStyle::new(
            (122, 14, 18),
            (208, 28, 34),
            (255, 102, 106),
            (255, 224, 168),
            SlotAnimEffect::FlameWave,
        )),
        _ => None,
    }
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// Maps normalized progress `t in [0, 1)` clockwise along the 4 edges of `rect`.
fn perimeter_point(rect: Rect, t: f32) -> Vec2 {
    let inset = 2.0;
    let x0 = rect.x + inset;
    let y0 = rect.y + inset;
    let w = (rect.w - inset * 2.0).max(2.0);
    let h = (rect.h - inset * 2.0).max(2.0);
    let perim = 2.0 * (w + h);
    let mut d = t.rem_euclid(1.0) * perim;
    if d <= w {
        vec2(x0 + d, y0)
    } else if {
        d -= w;
        d <= h
    } {
        vec2(x0 + w, y0 + d)
    } else if {
        d -= h;
        d <= w
    } {
        vec2(x0 + w - d, y0 + h)
    } else {
        d -= w;
        vec2(x0, y0 + h - d)
    }
}

/// Renders either a clean WHITE normal slot or an animated glossy faceted VIP/Set crystal frame.
pub(super) fn draw_item_slot_box(
    rect: Rect,
    vip_style: Option<SlotVisualStyle>,
    hovered: bool,
    selected: bool,
    animate: bool,
) {
    let time = if animate { get_time() as f32 } else { 0.0 };
    let phase = (rect.x * 0.017 + rect.y * 0.023) % 6.283;

    if selected || hovered {
        let glow = Rect::new(rect.x - 1.5, rect.y - 1.5, rect.w + 3.0, rect.h + 3.0);
        rounded(
            glow,
            7.5,
            if selected {
                Color::from_rgba(248, 196, 44, 235)
            } else {
                Color::from_rgba(212, 154, 72, 145)
            },
        );
    }

    if let Some(style) = vip_style {
        let pulse = if animate {
            (time * 3.1 + phase).sin() * 0.5 + 0.5
        } else {
            0.5
        };

        if style.effect == SlotAnimEffect::RainbowPrismatic {
            if animate {
                // Soft iridescent outer aura matching the live liquid mesh colors around all 4 edges
                draw_liquid_rainbow_mesh(
                    Rect::new(rect.x - 2.0, rect.y - 2.0, rect.w + 4.0, rect.h + 4.0),
                    8.5,
                    time,
                    phase,
                    1.05,
                    0.26 + pulse * 0.16,
                );
            }
            // Deep lustrous iridescent border (no flat single-color outline!)
            draw_liquid_rainbow_mesh(rect, 7.0, time, phase, 0.68, 1.0);
            // Silky-smooth 2D organic liquid aurora fill
            let inner = Rect::new(
                rect.x + 2.0,
                rect.y + 2.0,
                (rect.w - 4.0).max(4.0),
                (rect.h - 4.0).max(4.0),
            );
            draw_liquid_rainbow_mesh(inner, 5.5, time, phase, 1.02, 1.0);
            // Subtle glossy top crystal highlight (non-overlapping mesh -> zero dark corner dots!)
            draw_rounded_solid_mesh(
                Rect::new(
                    inner.x + 2.0,
                    inner.y + 1.5,
                    (inner.w - 4.0).max(2.0),
                    (inner.h * 0.36).max(2.0),
                ),
                4.0,
                Color::new(1.0, 1.0, 1.0, 0.22 + pulse * 0.10),
            );
            if animate {
                let sweep = (time * 0.72 + phase * 0.15).rem_euclid(1.8);
                if sweep <= 1.0 {
                    let cx = inner.x + inner.w * sweep;
                    let x1 = (cx - 6.0).clamp(inner.x + 3.0, inner.right() - 3.0);
                    let x2 = (cx + 6.0).clamp(inner.x + 3.0, inner.right() - 3.0);
                    draw_line(
                        x1,
                        inner.bottom() - 3.5,
                        x2,
                        inner.y + 3.5,
                        4.5,
                        Color::new(1.0, 1.0, 1.0, 0.28),
                    );
                }
            }
            return;
        }

        // Dynamic color breathing (especially rich on PrismShimmer sets like Beerus & Kaio!)
        let (border, mid, bright) = if animate && style.effect == SlotAnimEffect::PrismShimmer {
            let shift = (time * 1.9 + phase).sin() * 0.5 + 0.5;
            (
                lerp_color(style.border, style.mid, shift * 0.3),
                lerp_color(style.mid, style.bright, shift * 0.28),
                lerp_color(style.bright, style.accent, shift * 0.65),
            )
        } else {
            (
                style.border,
                lerp_color(style.mid, style.bright, pulse * 0.14),
                style.bright,
            )
        };

        // Subtle breathing outer energy halo (clean single-pass mesh, no dark corner dots)
        if animate {
            let halo_alpha = match style.effect {
                SlotAnimEffect::PulseRing | SlotAnimEffect::PrismShimmer => 0.16 + pulse * 0.24,
                SlotAnimEffect::FlameWave | SlotAnimEffect::LightningBorder => 0.14 + pulse * 0.20,
                _ => 0.10 + pulse * 0.12,
            };
            let halo = Rect::new(rect.x - 1.4, rect.y - 1.4, rect.w + 2.8, rect.h + 2.8);
            draw_rounded_solid_mesh(
                halo,
                8.0,
                Color::new(bright.r, bright.g, bright.b, halo_alpha),
            );
        }

        // Glossy faceted VIP/Set crystal base (clean non-overlapping meshes)
        draw_rounded_solid_mesh(rect, 7.0, border);
        let inner = Rect::new(
            rect.x + 2.0,
            rect.y + 2.0,
            (rect.w - 4.0).max(4.0),
            (rect.h - 4.0).max(4.0),
        );
        draw_rounded_solid_mesh(inner, 5.5, mid);
        draw_rounded_solid_mesh(
            Rect::new(
                inner.x + 1.5,
                inner.y + 1.5,
                (inner.w - 3.0).max(2.0),
                (inner.h * 0.44).max(2.0),
            ),
            4.0,
            Color::new(bright.r, bright.g, bright.b, 0.44 + pulse * 0.14),
        );
        let core = Rect::new(
            rect.x + 5.0,
            rect.y + 5.0,
            (rect.w - 10.0).max(6.0),
            (rect.h - 10.0).max(6.0),
        );
        draw_rounded_solid_mesh(core, 4.0, Color::new(border.r, border.g, border.b, 0.26));

        // Background shimmer sweep inside the crystal before drawing the item icon
        if animate
            && matches!(
                style.effect,
                SlotAnimEffect::DiagonalSheen | SlotAnimEffect::PrismShimmer
            )
        {
            let sweep = (time * 0.85 + phase * 0.15).rem_euclid(1.6);
            if sweep <= 1.0 {
                let cx = inner.x + inner.w * sweep;
                let band = Color::new(style.accent.r, style.accent.g, style.accent.b, 0.34);
                let x1 = (cx - 6.0).clamp(inner.x + 2.0, inner.right() - 2.0);
                let x2 = (cx + 6.0).clamp(inner.x + 2.0, inner.right() - 2.0);
                draw_line(x1, inner.bottom() - 3.0, x2, inner.y + 3.0, 5.0, band);
            }
        }
    } else {
        // Clean normal WHITE slot (empty or regular non-VIP item)
        let border = if selected {
            Color::from_rgba(196, 118, 24, 255)
        } else {
            Color::from_rgba(176, 144, 108, 255)
        };
        let fill = if selected {
            Color::from_rgba(255, 248, 224, 255)
        } else if hovered {
            Color::from_rgba(255, 253, 246, 255)
        } else {
            WHITE
        };
        rounded(rect, 6.5, border);
        let inner = Rect::new(
            rect.x + 1.5,
            rect.y + 1.5,
            (rect.w - 3.0).max(4.0),
            (rect.h - 3.0).max(4.0),
        );
        rounded(inner, 5.0, fill);
        draw_line(
            inner.x + 4.0,
            inner.bottom() - 1.0,
            inner.right() - 4.0,
            inner.bottom() - 1.0,
            1.0,
            Color::from_rgba(232, 226, 216, 200),
        );
    }
}

/// Draws live foreground animated border effects (orbiting stars, electric arcs, rising flames,
/// crystal sparkles) ON TOP of the slot edge so icons never hide the VIP animation.
pub(super) fn draw_item_slot_fx_overlay(
    rect: Rect,
    vip_style: Option<SlotVisualStyle>,
    animate: bool,
) {
    let Some(style) = vip_style else {
        return;
    };
    if !animate {
        let spark = Color::from_rgba(255, 255, 255, 215);
        draw_circle(rect.x + 4.5, rect.y + 4.5, 1.4, spark);
        draw_circle(rect.right() - 4.5, rect.bottom() - 4.5, 1.3, spark);
        return;
    }

    let time = get_time() as f32;
    let phase = (rect.x * 0.017 + rect.y * 0.023) % 6.283;

    match style.effect {
        SlotAnimEffect::RainbowPrismatic => {
            // Two sleek luminous pearl-white comets gliding along the iridescent border + crisp diamond glints
            for comet in 0..2 {
                let head_t =
                    (time * 0.42 + phase * 0.16 + comet as f32 * 0.5).rem_euclid(1.0);
                for step in (1..=4).rev() {
                    let tail_t = (head_t - step as f32 * 0.018).rem_euclid(1.0);
                    let p = perimeter_point(rect, tail_t);
                    let a = (0.58 - step as f32 * 0.11).max(0.10);
                    draw_circle(
                        p.x,
                        p.y,
                        (1.6 - step as f32 * 0.22).max(0.6),
                        Color::new(1.0, 0.96, 1.0, a),
                    );
                }
                let head = perimeter_point(rect, head_t);
                draw_circle(head.x, head.y, 2.2, Color::new(1.0, 0.92, 1.0, 0.52));
                draw_circle(head.x, head.y, 1.2, WHITE);
            }
            for (idx, (cx, cy)) in [
                (rect.x + 5.5, rect.y + 5.5),
                (rect.right() - 5.5, rect.bottom() - 5.5),
            ]
            .into_iter()
            .enumerate()
            {
                let tw = (time * 3.8 + phase + idx as f32 * 2.5).sin() * 0.5 + 0.5;
                let arm = 1.6 + tw * 2.4;
                let c = Color::new(1.0, 0.97, 1.0, 0.55 + tw * 0.42);
                draw_line(cx - arm, cy, cx + arm, cy, 1.15, c);
                draw_line(cx, cy - arm, cx, cy + arm, 1.15, c);
                draw_circle(cx, cy, 0.9 + tw * 0.45, WHITE);
            }
        }
        SlotAnimEffect::OrbitSparks | SlotAnimEffect::PrismShimmer => {
            // Two luminous star comets orbiting clockwise around the perimeter with fading tails
            let speed = if style.effect == SlotAnimEffect::PrismShimmer {
                0.52
            } else {
                0.42
            };
            for comet in 0..2 {
                let head_t = (time * speed + phase * 0.16 + comet as f32 * 0.5).rem_euclid(1.0);
                for step in (1..=4).rev() {
                    let tail_t = (head_t - step as f32 * 0.022).rem_euclid(1.0);
                    let p = perimeter_point(rect, tail_t);
                    let a = 0.55 - step as f32 * 0.11;
                    draw_circle(
                        p.x,
                        p.y,
                        (2.0 - step as f32 * 0.28).max(0.7),
                        Color::new(style.bright.r, style.bright.g, style.bright.b, a),
                    );
                }
                let head = perimeter_point(rect, head_t);
                draw_circle(
                    head.x,
                    head.y,
                    2.6,
                    Color::new(style.accent.r, style.accent.g, style.accent.b, 0.55),
                );
                draw_circle(head.x, head.y, 1.5, WHITE);
            }
        }
        SlotAnimEffect::LightningBorder => {
            // Crackling electric zig-zag arcs jumping along the 4 sides of the frame
            let bucket = (time * 9.0 + phase * 2.0).floor();
            for arc in 0..2 {
                let start_t = ((bucket * 0.37 + arc as f32 * 0.5 + phase * 0.13) % 1.0).abs();
                let p0 = perimeter_point(rect, start_t);
                let p1 = perimeter_point(rect, start_t + 0.05);
                let p2 = perimeter_point(rect, start_t + 0.11);
                let p3 = perimeter_point(rect, start_t + 0.16);
                let j1 = ((bucket * 1.7 + arc as f32 * 3.1).sin()) * 2.4;
                let j2 = ((bucket * 2.3 + arc as f32 * 1.9).cos()) * 2.4;
                let m1 = vec2(p1.x + j1, p1.y - j2);
                let m2 = vec2(p2.x - j2, p2.y + j1);
                let glow = Color::new(style.bright.r, style.bright.g, style.bright.b, 0.82);
                let core = Color::new(style.accent.r, style.accent.g, style.accent.b, 0.96);
                draw_line(p0.x, p0.y, m1.x, m1.y, 2.2, glow);
                draw_line(m1.x, m1.y, m2.x, m2.y, 2.2, glow);
                draw_line(m2.x, m2.y, p3.x, p3.y, 2.2, glow);
                draw_line(p0.x, p0.y, m1.x, m1.y, 1.0, core);
                draw_line(m1.x, m1.y, m2.x, m2.y, 1.0, core);
                draw_line(m2.x, m2.y, p3.x, p3.y, 1.0, core);
            }
        }
        SlotAnimEffect::FlameWave => {
            // Warm fiery embers rising gently along left/right & bottom edges + pulsing hot glint
            for i in 0..4 {
                let prog = (time * 0.95 + phase * 0.25 + i as f32 * 0.25).rem_euclid(1.0);
                let x_frac = match i {
                    0 => 0.14,
                    1 => 0.86,
                    2 => 0.34,
                    _ => 0.68,
                };
                let sway = (prog * 6.283 + i as f32).sin() * 2.0;
                let ex = rect.x + rect.w * x_frac + sway;
                let ey = rect.bottom() - 3.0 - prog * (rect.h - 6.0);
                let alpha = (1.0 - prog) * 0.85;
                let r = (2.1 - prog * 1.1).max(0.7);
                draw_circle(
                    ex,
                    ey,
                    r + 0.8,
                    Color::new(style.bright.r, style.bright.g, style.bright.b, alpha * 0.55),
                );
                draw_circle(
                    ex,
                    ey,
                    r,
                    Color::new(style.accent.r, style.accent.g, style.accent.b, alpha),
                );
            }
            let head_t = (time * 0.35 + phase * 0.1).rem_euclid(1.0);
            let p = perimeter_point(rect, head_t);
            draw_circle(
                p.x,
                p.y,
                1.8,
                Color::new(style.accent.r, style.accent.g, style.accent.b, 0.9),
            );
        }
        SlotAnimEffect::PulseRing | SlotAnimEffect::DiagonalSheen => {
            // Twinkling 4-point crystal star flares at opposite corners + subtle edge glint
            let tw1 = (time * 4.2 + phase).sin() * 0.5 + 0.5;
            let tw2 = (time * 4.2 + phase + 2.4).sin() * 0.5 + 0.5;
            for (cx, cy, tw) in [
                (rect.x + 5.0, rect.y + 5.0, tw1),
                (rect.right() - 5.0, rect.bottom() - 5.0, tw2),
            ] {
                let arm = 2.0 + tw * 2.8;
                let c = Color::new(
                    style.accent.r,
                    style.accent.g,
                    style.accent.b,
                    0.55 + tw * 0.45,
                );
                draw_line(cx - arm, cy, cx + arm, cy, 1.2, c);
                draw_line(cx, cy - arm, cx, cy + arm, 1.2, c);
                draw_circle(cx, cy, 1.1 + tw * 0.6, WHITE);
            }
            if style.effect == SlotAnimEffect::PulseRing {
                let ring_a = 0.28 + tw1 * 0.48;
                let ring_c = Color::new(style.bright.r, style.bright.g, style.bright.b, ring_a);
                draw_line(
                    rect.x + 6.0,
                    rect.y + 1.2,
                    rect.right() - 6.0,
                    rect.y + 1.2,
                    1.4,
                    ring_c,
                );
                draw_line(
                    rect.x + 6.0,
                    rect.bottom() - 1.2,
                    rect.right() - 6.0,
                    rect.bottom() - 1.2,
                    1.4,
                    ring_c,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_jewel_slot(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    rect: Rect,
    slot: usize,
    item: Option<&ItemEntry>,
    full_activation_set: bool,
    selected: bool,
) -> bool {
    let hovered = ui.capture_pointer(rect);
    let slot_style = item.and_then(|entry| equipped_slot_style(slot, entry, full_activation_set));
    let animate = !state.mod_config.reduce_effects;
    if let Some(style) = slot_style {
        if style.effect == SlotAnimEffect::RainbowPrismatic {
            let tick = if animate { get_time() as f32 } else { 0.0 };
            let phase = (rect.x * 0.017 + rect.y * 0.023) % 6.283;
            for (spread, opacity) in [(4.5, 0.08), (2.5, 0.14)] {
                draw_liquid_rainbow_mesh(
                    inset(rect, -spread),
                    9.0,
                    tick,
                    phase,
                    1.05,
                    opacity,
                );
            }
        } else {
            for (spread, opacity) in [(5.0, 0.08), (3.0, 0.13), (1.5, 0.18)] {
                draw_rounded_solid_mesh(
                    inset(rect, -spread),
                    9.0,
                    Color {
                        a: opacity,
                        ..style.bright
                    },
                );
            }
        }
    }
    draw_item_slot_box(rect, slot_style, hovered, selected, animate);

    if let Some(entry) = item {
        if let Some(tpl) = state.item_templates.get(&entry.template_id) {
            let icon_pad = if slot == 5 {
                (rect.h * 0.038).max(1.0)
            } else {
                (rect.w * 0.12).max(3.0)
            };
            let icon_rect = Rect::new(
                rect.x + icon_pad,
                rect.y + icon_pad,
                rect.w - icon_pad * 2.0,
                rect.h - icon_pad * 2.0,
            );
            draw_ui_icon(ui, assets, net, tpl.icon_id, icon_rect);
        }
        draw_item_slot_fx_overlay(rect, slot_style, animate);
        if let Some(style) = slot_style {
            let tick = if animate { get_time() as f32 } else { 0.0 };
            let rainbow = style.effect == SlotAnimEffect::RainbowPrismatic;
            let count = if rainbow { 5usize } else { 9usize };
            for spark in 0..count {
                let point = perimeter_point(
                    inset(rect, 2.0),
                    (spark as f32 / count as f32 + tick * if rainbow { 0.06 } else { 0.08 }).fract(),
                );
                let brightness = (tick * if rainbow { 4.8 } else { 6.0 } + spark as f32 * 2.4).sin() * 0.5 + 0.5;
                let radius = (rect.h * if rainbow { 0.052 } else { 0.07 }).max(1.2)
                    * (0.55 + brightness * 0.45);
                let spark_tint = if rainbow {
                    Color::new(1.0, 0.94, 1.0, brightness * 0.30)
                } else {
                    Color {
                        a: brightness * 0.28,
                        ..style.accent
                    }
                };
                draw_circle(point.x, point.y, radius * 1.25, spark_tint);
                let line_c = Color {
                    a: if rainbow {
                        0.36 + brightness * 0.58
                    } else {
                        0.30 + brightness * 0.65
                    },
                    ..WHITE
                };
                draw_line(
                    point.x - radius,
                    point.y,
                    point.x + radius,
                    point.y,
                    if rainbow { 1.15 } else { 1.3 },
                    line_c,
                );
                draw_line(
                    point.x,
                    point.y - radius,
                    point.x,
                    point.y + radius,
                    if rainbow { 1.15 } else { 1.3 },
                    line_c,
                );
            }
        }
        // Star indicator badge if item has pha lê stars (option 107)
        if let Some(star) = entry
            .options
            .iter()
            .find(|o| o.option_id == 107 && o.param > 0)
            .map(|o| o.param)
        {
            text(
                ui,
                &format!("{star}*"),
                vec2(rect.right() - 2.0, rect.bottom() - 12.0),
                10.5,
                true,
                if slot_style.is_some() {
                    Color::from_rgba(255, 238, 72, 255)
                } else {
                    Color::from_rgba(198, 122, 12, 255)
                },
                1,
            );
        }
    }

    ui.pointer_tapped(rect)
}

fn compute_crit_damage_percent(equipment: &[Option<ItemEntry>]) -> i32 {
    let mut total: i32 = 0;
    for entry in equipment.iter().flatten() {
        for opt in &entry.options {
            if opt.option_id == 5 {
                total = total.saturating_add(i32::from(opt.param));
            }
        }
    }
    total
}

fn compute_showcase_character_placement(
    avail_w: f32,
    avail_top: f32,
    avail_bot: f32,
    unit: f32,
    bounds: Option<(f32, f32, f32, f32)>,
) -> (f32, f32, f32) {
    let (min_x, max_x, min_y, max_y) = bounds.unwrap_or((-15.0, 15.0, -48.0, 1.0));
    let logical_w = (max_x - min_x).max(22.0);
    let logical_h = (max_y - min_y).max(34.0);
    let avail_h = (avail_bot - avail_top).max(160.0 * unit);

    let scale_by_h = (avail_h * 0.78) / logical_h;
    let scale_by_w = (avail_w * 0.84) / logical_w;
    let scale = scale_by_h.min(scale_by_w).clamp(2.4 * unit, 4.0 * unit);

    let bounds_mid_x = (min_x + max_x) * 0.5;
    let offset_x = -bounds_mid_x * scale;

    let visual_mid_y = avail_top + avail_h * 0.52;
    let bounds_mid_y = (min_y + max_y) * 0.5;
    let feet_y = visual_mid_y - bounds_mid_y * scale;
    (offset_x, feet_y, scale)
}

fn draw_left_showcase_card(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    card: Rect,
    unit: f32,
) {
    draw_parchment_box(card, 9.0 * unit, CARD_BORDER, CARD_BG_TOP, CARD_BG_BOT);

    let show_pet = state.active_panel == ActivePanel::Pet;
    let pet_parts = state.pet_preview_parts().filter(|_| show_pet);
    if show_pet && pet_parts.is_none() {
        let message = if state.player.have_pet {
            "Đang tải ngoại hình đệ tử…"
        } else {
            "Bạn chưa có đệ tử."
        };
        menu_text(
            ui,
            message,
            card.center(),
            22.0 * unit,
            card.w - 36.0 * unit,
            true,
            INK_DARK,
            2,
        );
        return;
    }
    let (stamina, max_stamina) = if show_pet {
        (state.pet.stamina, state.pet.max_stamina)
    } else {
        (state.player.stamina, state.player.max_stamina)
    };
    let show_stamina = max_stamina > 0;
    if show_pet {
        menu_text(
            ui,
            &format!(
                "{} · {}",
                state.pet.name.trim_start_matches(['$', '#']),
                pet_ui::current_status_name(state.pet.status),
            ),
            vec2(card.center().x, card.y + 13.0 * unit),
            (20.0 * unit).max(12.0),
            card.w - 36.0 * unit,
            true,
            INK_ACTIVE_GREEN,
            2,
        );
    }
    let divider_y = card.bottom() - 126.0 * unit;
    let side_pad = 18.0 * unit;
    let slot_gap = 4.0 * unit;
    let slot_w = 84.0 * unit;
    let slot_h = 62.0 * unit;
    let actual_col_h = slot_h * 5.0 + slot_gap * 4.0;
    let col_y0 = card.y + 45.0 * unit;
    let ruby_y = col_y0 + actual_col_h + 14.0 * unit;

    let (head_part, body_part, leg_part) =
        pet_parts.unwrap_or((state.player.head, state.player.body, state.player.leg));
    let avail_w = (card.w - (side_pad + slot_w) * 2.0 - 20.0 * unit).max(120.0 * unit);
    let avail_top = card.y + (if show_stamina { 72.0 } else { 18.0 }) * unit;
    let avail_bot = ruby_y - 14.0 * unit;
    let bounds = character_sprite_logical_bounds(assets, head_part, body_part, leg_part);
    let (char_offset_x, char_feet_y, char_scale) =
        compute_showcase_character_placement(avail_w, avail_top, avail_bot, unit, bounds);
    let char_x = card.center().x + char_offset_x;
    let effect_scale = (char_scale * 0.85).min(3.2 * unit);
    let aura_boost = if state.player.visuals.aura == 95 { 1.18 } else { 1.0 };
    let aura_scale = (char_scale * 0.96 * aura_boost).min(3.8 * unit);
    let idle_cf = usize::from((state.simulation_tick / 14) % 2 == 1);
    let showcase_top = if show_stamina { avail_top } else { card.y + 6.0 * unit };
    let showcase_clip = Rect::new(
        card.x + 6.0 * unit,
        showcase_top,
        (card.w - 12.0 * unit).max(40.0),
        (divider_y - showcase_top - 2.0 * unit).max(120.0),
    );
    clip(ui, Some(showcase_clip));
    if !state.mod_config.reduce_effects {
        let equipment = if show_pet { &state.pet.equipment } else { &state.player.equipment };
        draw_equipped_activation_glow(
            equipment,
            vec2(char_x, char_feet_y),
            effect_scale,
            state.simulation_tick,
            true,
        );
    }
    if show_pet {
        draw_character_sprite_scaled(
            assets,
            net,
            char_x,
            char_feet_y,
            char_scale,
            1,
            idle_cf,
            head_part,
            body_part,
            leg_part,
        );
    } else {
        let visuals = &state.player.visuals;
        let tick = (state.simulation_tick / 4) as usize;
        let bag_bounds = Rect::new(
            card.x + side_pad + slot_w - 4.0 * unit,
            (avail_top - 8.0 * unit).max(card.y + 8.0 * unit),
            avail_w + 26.0 * unit,
            (avail_bot - avail_top + 10.0 * unit).max(140.0 * unit),
        );
        if visuals.aura >= 0 {
            draw_frame_image_scaled(
                assets,
                net,
                &format!("aura_{}_0", visuals.aura),
                tick,
                char_x,
                char_feet_y + 4.0 * unit,
                aura_scale,
                false,
                true,
            );
        }
        if visuals.set_effect >= 0 {
            draw_frame_image_scaled(
                assets,
                net,
                &format!("set_eff_{}_0", visuals.set_effect),
                tick,
                char_x,
                char_feet_y + 4.0 * unit,
                effect_scale,
                false,
                true,
            );
        }
        draw_bag_accessory_preview(state, assets, net, char_x, char_feet_y, char_scale, bag_bounds);
        draw_character_sprite_scaled(
            assets,
            net,
            char_x,
            char_feet_y,
            char_scale,
            1,
            idle_cf,
            head_part,
            body_part,
            leg_part,
        );
        if visuals.aura >= 0 {
            draw_frame_image_scaled(
                assets,
                net,
                &format!("aura_{}_1", visuals.aura),
                tick,
                char_x,
                char_feet_y + 4.0 * unit,
                aura_scale,
                false,
                true,
            );
        }
    }
    if !state.mod_config.reduce_effects {
        let equipment = if show_pet { &state.pet.equipment } else { &state.player.equipment };
        draw_equipped_activation_glow(
            equipment,
            vec2(char_x, char_feet_y),
            effect_scale,
            state.simulation_tick,
            false,
        );
    }
    clip(ui, None);

    if show_stamina {
        let bar_w = avail_w.min(176.0 * unit);
        let label = format!(
            "Thể lực {}",
            pet_ui::format_pet_resource(i64::from(stamina), i64::from(max_stamina)),
        );
        menu_text(
            ui,
            &label,
            vec2(card.center().x, card.y + 37.0 * unit),
            15.0 * unit,
            avail_w,
            true,
            INK_DARK,
            2,
        );
        pet_ui::draw_stamina_bar(
            ui,
            assets,
            Rect::new(
                card.center().x - bar_w * 0.5,
                card.y + 55.0 * unit,
                bar_w,
                11.0 * unit,
            ),
            stamina,
            max_stamina,
        );
    }

    // Clone equipment slice reference cleanly so we can mutate ui/state on click
    let equip_snapshot: Vec<Option<ItemEntry>> = if show_pet {
        state.pet.equipment.clone()
    } else {
        state.player.equipment.clone()
    };
    let full_activation_set = equipped_activation_style(&equip_snapshot).is_some();

    // Left 5 jewel slots (0..=4)
    for row in 0..5usize {
        let rect = Rect::new(
            card.x + side_pad,
            col_y0 + row as f32 * (slot_h + slot_gap),
            slot_w,
            slot_h,
        );
        let entry = equip_snapshot.get(row).and_then(Option::as_ref);
        let selected = if show_pet {
            ui.panel_ui.pet.popup == Some(pet_ui::PetPopup::UnequipSlot(row))
        } else {
            ui.panel_ui
                .item
                .is_some_and(|s| s.container == ItemContainer::Equipment && s.slot == row)
        };
        if draw_jewel_slot(
            ui,
            state,
            assets,
            net,
            rect,
            row,
            entry,
            full_activation_set,
            selected,
        ) {
            if let Some(it) = entry {
                open_paperdoll_slot_popup(ui, state, show_pet, row, it.template_id, rect);
            }
        }
    }

    // Right 5 jewel slots (5..=9)
    for row in 0..5usize {
        let slot_idx = 5 + row;
        let rect = Rect::new(
            card.right() - side_pad - slot_w,
            col_y0 + row as f32 * (slot_h + slot_gap),
            slot_w,
            slot_h,
        );
        let entry = equip_snapshot.get(slot_idx).and_then(Option::as_ref);
        let selected = if show_pet {
            ui.panel_ui.pet.popup == Some(pet_ui::PetPopup::UnequipSlot(slot_idx))
        } else {
            ui.panel_ui
                .item
                .is_some_and(|s| s.container == ItemContainer::Equipment && s.slot == slot_idx)
        };
        if draw_jewel_slot(
            ui,
            state,
            assets,
            net,
            rect,
            slot_idx,
            entry,
            full_activation_set,
            selected,
        ) {
            if let Some(it) = entry {
                open_paperdoll_slot_popup(
                    ui,
                    state,
                    show_pet,
                    slot_idx,
                    it.template_id,
                    rect,
                );
            }
        }
    }

    // Bottom 4 ruby special slots (10..=13) centered below character
    let ruby_gap = 9.0 * unit;
    let ruby_total_w = slot_w * 4.0 + ruby_gap * 3.0;
    let ruby_x0 = card.center().x - ruby_total_w * 0.5;
    for col in 0..4usize {
        let slot_idx = 10 + col;
        let rect = Rect::new(
            ruby_x0 + col as f32 * (slot_w + ruby_gap),
            ruby_y,
            slot_w,
            slot_h,
        );
        let entry = equip_snapshot.get(slot_idx).and_then(Option::as_ref);
        let selected = !show_pet
            && ui
                .panel_ui
                .item
                .is_some_and(|s| s.container == ItemContainer::Equipment && s.slot == slot_idx);
        if draw_jewel_slot(
            ui,
            state,
            assets,
            net,
            rect,
            slot_idx,
            entry,
            full_activation_set,
            selected,
        ) {
            if let Some(it) = entry {
                open_paperdoll_slot_popup(
                    ui,
                    state,
                    show_pet,
                    slot_idx,
                    it.template_id,
                    rect,
                );
            }
        }
    }

    // Horizontal divider above summary stats
    draw_line(
        card.x + 34.0 * unit,
        divider_y,
        card.right() - 34.0 * unit,
        divider_y,
        3.0 * unit,
        DIVIDER_BROWN,
    );

    // Summary Stats Block (EXACT match to reference screenshot!)
    let (pow, max_hp, max_mp, dmg, def, crit, sdcm) = if show_pet {
        (
            state.pet.power,
            state.pet.max_hp,
            state.pet.max_mp,
            state.pet.damage,
            state.pet.defense,
            state.pet.critical,
            compute_crit_damage_percent(&state.pet.equipment),
        )
    } else {
        (
            state.player.power,
            state.player.max_hp,
            state.player.max_mp,
            state.player.damage,
            state.player.defense,
            state.player.critical,
            compute_crit_damage_percent(&state.player.equipment),
        )
    };

    menu_text(
        ui,
        &format!("Sức mạnh: {}", format_number_vi(pow)),
        vec2(card.center().x, divider_y + 7.0 * unit),
        25.0 * unit,
        card.w - 42.0 * unit,
        true,
        INK_RED,
        2,
    );

    let left_x = card.x + 32.0 * unit;
    let right_x = card.x + card.w * 0.565;
    let row0_y = divider_y + 36.0 * unit;
    let row_step = 25.0 * unit;
    let (hp, mp) = if show_pet {
        (state.pet.hp, state.pet.mp)
    } else {
        (state.player.hp, state.player.mp)
    };
    let left_lines = [
        format!("HP: {}", pet_ui::format_pet_resource(hp, max_hp)),
        format!("Sức đánh: {}", format_number_vi(dmg)),
        format!("Chí mạng: {crit}%"),
    ];
    let right_lines = [
        format!("KI: {}", pet_ui::format_pet_resource(mp, max_mp)),
        format!("Giáp: {}", format_number_vi(def)),
        format!("Sát thương chí mạng: {sdcm}%"),
    ];
    for (index, (left, right)) in left_lines.iter().zip(&right_lines).enumerate() {
        let y = row0_y + index as f32 * row_step;
        menu_text(
            ui,
            left,
            vec2(left_x, y),
            22.0 * unit,
            right_x - left_x - 10.0 * unit,
            false,
            BLACK,
            0,
        );
        menu_text(
            ui,
            right,
            vec2(right_x, y),
            22.0 * unit,
            card.right() - right_x - 18.0 * unit,
            false,
            BLACK,
            0,
        );
    }
}

fn open_paperdoll_slot_popup(
    ui: &mut UiController,
    state: &mut GameState,
    is_pet: bool,
    slot: usize,
    template_id: i16,
    anchor: Rect,
) {
    if is_pet {
        ui.panel_ui.pet.popup = Some(pet_ui::PetPopup::UnequipSlot(slot));
        ui.panel_ui.pet.popup_align_right = false;
    } else {
        ui.panel_ui.item = Some(ItemSelection {
            container: ItemContainer::Equipment,
            slot,
            template_id,
        });
        ui.panel_ui.item_align_right = false;
    }
    ui.panel_ui.detail = ScrollState::default();
    ui.panel_ui.context_menu.open_rect(anchor);
    state.item_dialog_open = true;
}

pub(super) fn draw_subtab_bar_pub(
    ui: &mut UiController,
    card: Rect,
    unit: f32,
    labels: &[&str],
    active: usize,
) -> (Option<usize>, f32) {
    draw_subtab_bar(ui, card, unit, labels, active)
}

/// Draws an authentic Ngọc Rồng sub-tab bar inside the top of the Right Card:
/// glossy NRO orange game button (`btn0`) for the active sub-tab and warm wood-parchment tabs for inactive ones.
fn draw_subtab_bar(
    ui: &mut UiController,
    card: Rect,
    unit: f32,
    labels: &[&str],
    active: usize,
) -> (Option<usize>, f32) {
    let multi = labels.len() > 1;
    let keyboard = &mut ui.panel_ui.unified.keyboard;
    let bar_h = if keyboard.panel == Some(ActivePanel::Clan) && multi { 57.0 } else { 44.0 } * unit;
    let focused = keyboard.register(SUBTABS, if multi { labels.len() } else { 0 }, active);
    let activate = keyboard.activate;
    let label_size = if !multi { 20.0 } else { 18.0 };
    let pad_x = 8.0 * unit;
    let gap = if multi { 5.0 * unit } else { 0.0 };
    let step = (card.w - pad_x * 2.0 - gap * (labels.len().saturating_sub(1)) as f32)
        / labels.len().max(1) as f32;
    let mut clicked = None;

    for (idx, label) in labels.iter().enumerate() {
        let rect = Rect::new(
            card.x + pad_x + idx as f32 * (step + gap),
            card.y + 4.5 * unit,
            step,
            bar_h - 7.5 * unit,
        );
        let hovered = multi && ui.capture_pointer(rect);
        let is_active = idx == active;

        if multi {
            let kind = if is_active {
                NroBtnKind::Orange
            } else {
                NroBtnKind::Wood
            };
            ui.draw_nro_game_button(
                rect,
                label,
                (label_size * unit).clamp(12.0, 18.0),
                kind,
                hovered && !is_active,
            );
        } else {
            menu_text(
                ui,
                label,
                vec2(rect.center().x, rect.y + (rect.h - label_size * unit) * 0.42),
                label_size * unit,
                rect.w - 8.0 * unit,
                true,
                Color::from_rgba(148, 62, 12, 255),
                2,
            );
        }

        if focused == Some(idx) {
            draw_keyboard_focus(rect);
        }
        if multi && (ui.pointer_tapped(rect) || (activate && focused == Some(idx))) {
            clicked = Some(idx);
        }
    }

    let line_y = card.y + bar_h + 1.0 * unit;
    draw_line(
        card.x + 5.0 * unit,
        line_y,
        card.right() - 5.0 * unit,
        line_y,
        1.8 * unit,
        DIVIDER_ORANGE,
    );
    (clicked, line_y + 6.0 * unit)
}

/// Builds a synthetic `SidebarLayout` whose `content` & `bounds` map directly to the Right Card body,
/// allowing existing battle-tested panels (`draw_quest_list`, `draw_inventory`, `clan_ui`, `pet_ui`, `draw_functions`)
/// to render inside the unified menu with the existing protocol logic.
fn right_card_layout(content: Rect, card: Rect, unit: f32) -> SidebarLayout {
    SidebarLayout {
        bounds: card,
        header: Rect::new(card.x, card.y, card.w, 0.0),
        tabs: [Rect::default(); 5],
        content,
        footer: Rect::new(card.x, card.bottom() - 26.0 * unit, card.w, 24.0 * unit),
        close: Rect::default(),
        unit: unit.min(1.0),
    }
}

fn mod_control_activated(ui: &mut UiController, rect: Rect) -> bool {
    let keyboard = &mut ui.panel_ui.unified.keyboard;
    let index = keyboard.counts[ROWS];
    keyboard.counts[ROWS] += 1;
    let focused = !keyboard.suspended && keyboard.focus == Some((ROWS, index));
    if focused {
        draw_keyboard_focus(rect);
        if std::mem::take(&mut keyboard.activate) {
            return true;
        }
    }
    ui.pointer_tapped(rect)
}

#[path = "illustrated_pages.rs"]
mod illustrated_pages;
#[path = "training_menu.rs"]
mod training_menu;
#[path = "skill_dialog.rs"]
mod skill_dialog;
pub(super) use skill_dialog::skill_dialog_event;
#[path = "functions_menu.rs"]
mod functions_menu;
fn illustrated(panel:ActivePanel)->bool {
    matches!(panel, ActivePanel::ModSettings | ActivePanel::Quests | ActivePanel::Skills | ActivePanel::MainMenu)
}
#[path = "menu_art.rs"]
mod menu_art;
#[path = "quest_menu.rs"]
mod quest_menu;
#[path = "mod_menu.rs"]
mod mod_menu;

/// Main entry point for the unified menu.
pub(super) fn draw_unified_menu(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) -> bool {
    if !should_use_unified_menu(state.active_panel, state.mod_config.classic_menu) {
        return false;
    }

    if state.active_panel == ActivePanel::CharacterStats {
        state.active_panel = ActivePanel::Skills;
        ui.panel_ui.unified.skills_subtab = CHARACTER_SKILLS_SUBTAB;
        ui.panel_ui.list = ScrollState::default();
    }

    if !state.item_dialog_open {
        ui.panel_ui.item = None;
        ui.panel_ui.skill = None;
        ui.panel_ui.shop = None;
        ui.panel_ui.pet.popup = None;
        ui.panel_ui.clan.detail_clan = None;
    }

    ui.panel_ui.unified.on_open();
    let layout = MenuLayout::new(ui.view);
    ui.pointer_captured.set(true);

    let pointer_input = input(ui, false);
    let inside = layout.outer.contains(pointer_input.pointer)
        || layout.close.contains(pointer_input.pointer)
        || crate::mobile_touch::pointer_in_android_ime_bar(
            ui.view.width,
            state.mobile_touch.os_keyboard_open,
            pointer_input.pointer,
        );
    let confirming_kick = state.active_panel == ActivePanel::Clan
        && state.clan.pending_kick_member.is_some();
    let context_open = confirming_kick
        || ui.panel_ui.item.is_some()
        || ui.panel_ui.skill.is_some()
        || ui.panel_ui.pet.has_popup()
        || ui.panel_ui.clan.detail_clan.is_some()
        || state.pending_sale.is_some()
        || state.pending_item_confirmation.is_some()
        || state.consignment_draft.is_some();

    let typing_in_menu = ui.panel_ui.wants_clan_keyboard()
        || state.mobile_touch.os_keyboard_open;

    if !context_open && ui.panel_ui.dismiss_outside(inside, pointer_input) {
        if typing_in_menu {
            // While typing (e.g. Clan chat on Mobile), tapping outside only hides
            // the soft keyboard and keeps the menu open.
            ui.panel_ui.clan.clear_text_focus();
            crate::mobile_touch::dismiss_os_keyboard(state);
        } else {
            state.active_panel = ActivePanel::None;
            ui.panel_ui.closed();
            return true;
        }
    }

    let enabled = ui.input_enabled.get();
    ui.input_enabled.set(enabled && !context_open);

    // Subtle pop-in scale/slide feel
    if illustrated(state.active_panel) {
        let v = ui.full_screen_rect();
        draw_rectangle(v.x, v.y, v.w, v.h, Color::from_rgba(30, 20, 25, 85));
    }
    let drop_shadow = Rect::new(
        layout.outer.x + 3.0,
        layout.outer.y + 4.0,
        layout.outer.w,
        layout.outer.h,
    );
    rounded(drop_shadow, 13.0, Color::from_rgba(0, 0, 0, 72));
    draw_parchment_box(layout.outer, 12.0, FRAME_BORDER, FRAME_BG_TOP, FRAME_BG_BOT);

    // Capture clicks on outer frame so they don't leak to the game world
    ui.capture_pointer(layout.outer);

    // External Orange-Red `[X]` Close Button
    if close_button(ui, assets, layout.close) {
        state.active_panel = ActivePanel::None;
        ui.panel_ui.closed();
        ui.input_enabled.set(enabled);
        return true;
    }

    let active_tab = unified_top_panel(state.active_panel);
    let active_index = MENU_TABS
        .iter()
        .position(|&(_, dest)| dest == active_tab)
        .unwrap_or_default();
    ui.panel_ui.unified.keyboard.update(
        active_tab,
        active_index,
        enabled && !context_open && !typing_in_menu && !state.chat_input_open
            && !state.mod_config.mobile_mode,
    );
    let keyboard = &ui.panel_ui.unified.keyboard;
    let main_focus = keyboard.focus.filter(|(group, _)| !keyboard.suspended && *group == MAIN_TABS);
    let activate = keyboard.activate;
    let tab_font_sz = (25.0 * layout.unit).max(12.0);
    for (index, ((caption, dest), rect)) in MENU_TABS.into_iter().zip(layout.tabs).enumerate() {
        let hovered = ui.capture_pointer(rect);
        let is_active = dest == active_tab;

        let warm_tab = is_active && illustrated(dest);
        if warm_tab {
            draw_parchment_box(
                rect, 7.0 * layout.unit, rgb(0x87360b), rgb(0xffd572), rgb(0xf88b24),
            );
        } else if is_active {
            draw_parchment_box(
                rect,
                7.0 * layout.unit,
                TAB_ACTIVE_BORDER,
                TAB_ACTIVE_TOP,
                TAB_ACTIVE_BOT,
            );
        } else {
            let top = if hovered {
                Color::from_rgba(255, 250, 236, 255)
            } else {
                TAB_INACTIVE_TOP
            };
            draw_parchment_box(
                rect,
                7.0 * layout.unit,
                TAB_INACTIVE_BORDER,
                top,
                TAB_INACTIVE_BOT,
            );
        }

        let ink = if warm_tab {
            menu_text(
                ui, caption, vec2(rect.center().x, rect.y + 13.0 * layout.unit),
                tab_font_sz, rect.w - 9.0 * layout.unit, true, rgb(0x9a3c04), 2,
            );
            WHITE
        } else if dest == ActivePanel::ModSettings {
            INK_RED
        } else if is_active {
            INK_ACTIVE_GREEN
        } else {
            INK_DARK
        };
        menu_text(
            ui,
            caption,
            vec2(rect.center().x, rect.y + 11.0 * layout.unit),
            tab_font_sz,
            rect.w - 9.0 * layout.unit,
            true,
            ink,
            2,
        );

        let focused = main_focus == Some((MAIN_TABS, index));
        if focused {
            draw_keyboard_focus(rect);
        }
        if !is_active && (ui.pointer_tapped(rect) || (activate && focused)) {
            state.active_panel = dest;
            state.item_dialog_open = false;
            ui.panel_ui.item = None;
            ui.panel_ui.skill = None;
            ui.panel_ui.pet.popup = None;
            ui.panel_ui.clan.detail_clan = None;
            ui.panel_ui.clan.clear_text_focus();
            ui.panel_ui.list = ScrollState::default();
            let keyboard = &mut ui.panel_ui.unified.keyboard;
            keyboard.panel = Some(dest);
            keyboard.activate = false;
            if dest == ActivePanel::Pet {
                ui.panel_ui.pet.request_pet_info(net, Instant::now());
            } else if dest == ActivePanel::Clan {
                ui.panel_ui.clan.force_refresh();
            }
        }
    }

    let own_frame = illustrated(state.active_panel);
    if state.active_panel != ActivePanel::Quests {
        ui.panel_ui.unified.quest_focus = None;
    }
    let right = if own_frame || state.active_panel == ActivePanel::Clan
    {
        layout.full_width_card()
    } else {
        draw_left_showcase_card(ui, state, assets, net, layout.left_card, layout.unit);
        layout.right_card
    };
    if !own_frame {
        draw_parchment_box(right, 9.0 * layout.unit, CARD_BORDER, CARD_BG_TOP, CARD_BG_BOT);
    }

    match state.active_panel {
        ActivePanel::Skills => {
            training_menu::draw(ui, state, assets, net, right, layout.unit);
        }
        ActivePanel::Quests => {
            quest_menu::draw(ui, state, assets, net, right, layout.unit);
        }
        ActivePanel::Pet => {
            let active_pet_tab = ui.panel_ui.pet.active_tab.min(3);
            let (clicked_sub, cy) = draw_subtab_bar(
                ui,
                right,
                layout.unit,
                &["Đệ Tử", "Trạng Thái", "Chỉ Số", "Túi Đồ"],
                active_pet_tab,
            );
            if let Some(next) = clicked_sub {
                ui.panel_ui.pet.active_tab = next;
                ui.panel_ui.pet.popup = None;
                ui.panel_ui.list = ScrollState::default();
            }
            let area = Rect::new(
                right.x + 6.0,
                cy,
                right.w - 12.0,
                (right.bottom() - cy - 6.0).max(80.0),
            );
            let sub = right_card_layout(area, right, layout.unit);
            pet_ui::draw_content(ui, state, assets, net, sub);
        }
        ActivePanel::Inventory | ActivePanel::Equipment => {
            let mode_idx = usize::from(state.mod_config.grid_inventory);
            let (clicked_sub, cy) = draw_subtab_bar(
                ui,
                right,
                layout.unit,
                &["Danh Sách", "Dạng Lưới"],
                mode_idx,
            );
            if let Some(next) = clicked_sub {
                state.mod_config.grid_inventory = next == 1;
                crate::rms::save_mod_prefs(&state.mod_config);
                ui.panel_ui.list = ScrollState::default();
            }
            let footer_h = 26.0 * layout.unit;
            let area = Rect::new(
                right.x + 6.0,
                cy + 2.0,
                right.w - 12.0,
                (right.bottom() - cy - footer_h - 8.0).max(80.0),
            );
            let sub = right_card_layout(area, right, layout.unit);
            inventory_ui::draw_inventory(ui, state, assets, net, sub);
            draw_currency_footer(
                ui,
                state,
                assets,
                Rect::new(
                    right.x + 4.0,
                    right.bottom() - footer_h - 3.0,
                    right.w - 8.0,
                    footer_h,
                ),
                layout.unit.min(0.95),
            );
        }
        ActivePanel::Clan => {
            clan_ui::draw_unified_clan_panel(ui, state, assets, net, right, layout.unit);
        }
        ActivePanel::ModSettings => {
            mod_menu::draw(ui, state, assets, net, right, layout.unit);
        }
        _ => {
            functions_menu::draw(ui, state, assets, net, right, layout.unit);
        }
    }

    // Restore input and render native detail/action popups on top of the unified window!
    ui.input_enabled.set(enabled);
    if confirming_kick {
        clan_ui::draw_clan_kick_confirmation(ui, state, net);
        return true;
    }
    if state.pending_item_confirmation.is_some() {
        return true;
    }
    if ui.panel_ui.item.is_some() {
        draw_item_detail(ui, state, assets, net);
    } else if ui.panel_ui.skill.is_some() {
        draw_skill_detail(ui, state, assets, net);
    } else if ui.panel_ui.pet.has_popup() {
        pet_ui::draw_item_detail(ui, state, assets, net);
    } else if ui.panel_ui.clan.detail_clan.is_some() {
        clan_ui::draw_clan_detail(ui, state, assets, net);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_keyboard_moves_between_groups_and_wraps_their_items() {
        let mut keyboard = MenuKeyboard::default();
        keyboard.register(MAIN_TABS, MENU_TABS.len(), 2);
        keyboard.register(SUBTABS, SKILLS_SUBTABS.len(), 0);
        keyboard.register(ROWS, 5, 0);
        keyboard.move_group(false);
        assert_eq!(keyboard.focus, Some((MAIN_TABS, 2)));
        keyboard.move_group(false);
        assert_eq!(keyboard.focus, Some((SUBTABS, 0)));
        keyboard.move_group(false);
        keyboard.move_item(true, 2);
        assert_eq!(keyboard.focus, Some((ROWS, 4)));
        keyboard.move_group(true);
        assert_eq!(keyboard.focus, Some((SUBTABS, 0)));
        keyboard.register(SUBTABS, 0, 0);
        keyboard.move_group(true);
        assert_eq!(keyboard.focus, Some((MAIN_TABS, 2)));
    }

    #[test]
    fn menu_keyboard_preserves_focus_under_modal_without_activating_a_replaced_row() {
        let mut keyboard = MenuKeyboard {
            focus: Some((ROWS, 3)),
            suspended: true,
            ..MenuKeyboard::default()
        };
        assert_eq!(keyboard.register(ROWS, 4, 0), None);
        keyboard.suspended = false;
        assert_eq!(keyboard.register(ROWS, 4, 0), Some(3));
        keyboard.activate = true;
        assert_eq!(keyboard.register(ROWS, 2, 0), Some(0));
        assert!(!keyboard.activate);
    }
    use crate::state::ItemOptionValue;

    #[test]
    fn unified_panels_include_aliases_and_exclude_external_dialogs() {
        for panel in [
            ActivePanel::Quests,
            ActivePanel::CharacterStats,
            ActivePanel::Pet,
            ActivePanel::Skills,
            ActivePanel::Inventory,
            ActivePanel::Equipment,
            ActivePanel::Clan,
            ActivePanel::ModSettings,
            ActivePanel::MainMenu,
        ] {
            assert!(is_unified_panel(panel), "{panel:?} should use unified menu");
        }
        for external in [
            ActivePanel::None,
            ActivePanel::NpcMenu,
            ActivePanel::Shop,
            ActivePanel::Box,
            ActivePanel::Trade,
            ActivePanel::ZoneList,
            ActivePanel::Xmap,
            ActivePanel::WorldChat,
        ] {
            assert!(
                !is_unified_panel(external),
                "{external:?} should stay on its own panel"
            );
        }
        // Classic mode keeps the legacy sidebar and Mod popup.
        for panel in [
            ActivePanel::Quests,
            ActivePanel::Inventory,
            ActivePanel::Skills,
            ActivePanel::Clan,
            ActivePanel::ModSettings,
            ActivePanel::MainMenu,
        ] {
            assert!(should_use_unified_menu(panel, false));
            assert!(!should_use_unified_menu(panel, true));
        }
    }

    #[test]
    fn character_details_are_reached_from_skills() {
        assert_eq!(
            unified_top_panel(ActivePanel::CharacterStats),
            ActivePanel::Skills
        );
        assert_eq!(SKILLS_SUBTABS[CHARACTER_SKILLS_SUBTAB], "Nhân Vật");
        assert!(
            MENU_TABS
                .iter()
                .all(|&(_, panel)| panel != ActivePanel::CharacterStats)
        );
    }

    #[test]
    fn menu_layout_fits_cleanly_inside_viewport_across_resolutions() {
        for (w, h) in [
            (800.0, 480.0),
            (1024.0, 600.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
        ] {
            let view = UiView::new(w, h);
            let layout = MenuLayout::new(view);
            assert!(layout.outer.x >= 0.0 && layout.outer.y >= 10.0);
            assert!(layout.outer.right() <= view.width + 0.5);
            assert!(layout.outer.bottom() <= view.height + 0.5);
            assert!(layout.close.x >= layout.tabs.last().unwrap().right());
            assert!(layout.close.right() <= layout.outer.right() + 0.5);
            assert!(layout.close.right() <= view.width + 0.5);
            assert!(layout.close.bottom() <= view.height + 0.5);

            // The tabs stay inside the frame and clear of the close button.
            for i in 0..layout.tabs.len() {
                let tab = layout.tabs[i];
                assert!(tab.w > 40.0 && tab.h >= 24.0);
                assert!(tab.x >= layout.outer.x);
                assert!(tab.right() <= layout.outer.right() + 0.5);
                if i > 0 {
                    assert!(tab.x >= layout.tabs[i - 1].right());
                }
            }

            // Left and right cards are non-overlapping and sit below tabs inside outer frame
            assert!(layout.left_card.y > layout.tabs[0].bottom());
            assert!(layout.right_card.x > layout.left_card.right());
            assert!(layout.right_card.right() <= layout.outer.right() + 0.5);
            assert!(layout.left_card.bottom() <= layout.outer.bottom() + 0.5);
            assert!(layout.right_card.bottom() <= layout.outer.bottom() + 0.5);

            let clan = layout.full_width_card();
            assert_eq!(clan.x, layout.left_card.x);
            assert_eq!(clan.h, layout.right_card.h);
            assert!((clan.right() - layout.right_card.right()).abs() < 0.01);
            assert!(clan.w >= layout.right_card.w * 1.8);
        }
    }

    #[test]
    fn crit_damage_percent_sums_option_five_across_equipment() {
        let equip = vec![
            Some(ItemEntry {
                slot: 0,
                template_id: 1,
                quantity: 1,
                info: String::new(),
                content: String::new(),
                options: vec![
                    ItemOptionValue {
                        option_id: 5,
                        param: 35,
                    },
                    ItemOptionValue {
                        option_id: 47,
                        param: 120,
                    },
                ],
            }),
            None,
            Some(ItemEntry {
                slot: 2,
                template_id: 2,
                quantity: 1,
                info: String::new(),
                content: String::new(),
                options: vec![ItemOptionValue {
                    option_id: 5,
                    param: 15,
                }],
            }),
        ];
        assert_eq!(compute_crit_damage_percent(&equip), 50);
    }

    #[test]
    fn equipped_slot_style_requires_an_activation_set_option() {
        let state = GameState::new("127.0.0.1".to_owned(), 14445);
        let upgraded = ItemEntry {
            quantity: 1,
            options: vec![ItemOptionValue {
                option_id: 72,
                param: 10,
            }],
            ..Default::default()
        };
        assert!(activation_set_item_style(&upgraded).is_none());
        assert!(vip_item_style(&state, &upgraded).is_some());
    }

    #[test]
    fn equipped_glow_requires_five_matching_pieces_and_accepts_set_aliases() {
        let mut equipment = [251, 254, 251, 254, 251, 129].map(|option_id| {
            Some(ItemEntry {
                options: vec![ItemOptionValue { option_id, param: 0 }],
                ..Default::default()
            })
        });
        assert_eq!(equipped_activation_style(&equipment), activation_set_style(251));
        equipment[4] = equipment[5].clone();
        assert!(equipped_activation_style(&equipment).is_none());
        equipment[4] = None;
        assert!(equipped_activation_style(&equipment).is_none());
    }

    #[test]
    fn activation_set_item_style_gives_each_set_its_own_color() {
        let set_option_ids: [u16; 21] = [
            129, 127, 128, 130, 131, 132, 133, 134, 135, 250, 251, 252, 237, 241, 245, 233, 263,
            265, 267, 269, 273,
        ];
        let mut seen_mids = std::collections::HashSet::new();
        for &opt_id in &set_option_ids {
            let entry = ItemEntry {
                slot: 0,
                template_id: 1,
                quantity: 1,
                info: String::new(),
                content: String::new(),
                options: vec![ItemOptionValue {
                    option_id: opt_id,
                    param: 0,
                }],
            };
            let style = activation_set_item_style(&entry)
                .unwrap_or_else(|| panic!("Set option {opt_id} must have a visual style"));
            let key = (
                (style.mid.r * 255.0) as u8,
                (style.mid.g * 255.0) as u8,
                (style.mid.b * 255.0) as u8,
            );
            assert!(
                seen_mids.insert(key),
                "Activation set option {opt_id} collided with another set's mid color {key:?}"
            );
        }
    }

    #[test]
    fn showcase_character_scales_up_base_characters_and_fits_large_costumes() {
        let unit = 1.0_f32;
        let avail_w = 288.0;
        let avail_top = 18.0;
        let avail_bot = 371.0;

        let (base_dx, base_feet_y, base_scale) = compute_showcase_character_placement(
            avail_w,
            avail_top,
            avail_bot,
            unit,
            Some((-14.0, 14.0, -46.0, 0.0)),
        );
        assert!(
            (3.9..=4.01).contains(&base_scale),
            "base scale should stay crisp at 4.0x native HD / 2:1 integer, got {base_scale}"
        );
        assert!((base_dx).abs() < 0.01);
        let base_top = base_feet_y - 46.0 * base_scale;
        assert!(base_top >= avail_top);
        assert!(base_feet_y <= avail_bot);

        let (_big_dx, big_feet_y, big_scale) = compute_showcase_character_placement(
            avail_w,
            avail_top,
            avail_bot,
            unit,
            Some((-29.0, 29.0, -72.0, 1.0)),
        );
        assert!(big_scale >= 3.2 && big_scale < base_scale, "got {big_scale}");
        let big_top = big_feet_y - 72.0 * big_scale;
        let big_bot = big_feet_y + 1.0 * big_scale;
        assert!(big_top >= avail_top);
        assert!(big_bot <= avail_bot);
        assert!(58.0 * big_scale <= avail_w);
    }

    #[test]
    fn clan_exp_ratio_computes_progress_and_max_level_bounds() {
        let mut clan = crate::state::ClanInfo {
            clan_point: 2500,
            next_level_exp: 5000,
            ..Default::default()
        };
        assert!((clan_ui::clan_exp_ratio(&clan) - 0.5).abs() < 1e-5);
        assert_eq!(clan.experience_progress(), "2500/5000");

        clan.next_level_exp = 0;
        assert!((clan_ui::clan_exp_ratio(&clan) - 1.0).abs() < 1e-5);
        assert_eq!(clan.experience_progress(), "2500 (Tối đa)");

        clan.next_level_exp = -1;
        assert!((clan_ui::clan_exp_ratio(&clan) - 0.0).abs() < 1e-5);
    }

    #[test]
    fn accessory_and_costume_slots_use_three_tier_orange_gold_and_event_rainbow() {
        use crate::state::ItemTemplate;

        let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
        state.item_templates.insert(
            1806,
            ItemTemplate {
                id: 1806,
                item_type: 5,
                name: "Cải trang Goku SSJ5".to_owned(),
                ..Default::default()
            },
        );
        state.item_templates.insert(
            1814,
            ItemTemplate {
                id: 1814,
                item_type: 11,
                name: "Vạn Hồn Phiên".to_owned(),
                ..Default::default()
            },
        );
        state.item_templates.insert(
            1230,
            ItemTemplate {
                id: 1230,
                item_type: 11,
                name: "Hào Quang Rực Rỡ".to_owned(),
                ..Default::default()
            },
        );

        // Tier 1: <20% SD/HP/KI ("trang bị gà") -> Orange
        let weak_aura = ItemEntry {
            template_id: 1230,
            options: vec![
                ItemOptionValue { option_id: 50, param: 15 },
                ItemOptionValue { option_id: 77, param: 19 },
                ItemOptionValue { option_id: 103, param: 10 },
            ],
            ..Default::default()
        };
        assert_eq!(equipped_slot_style(8, &weak_aura, false), Some(SlotVisualStyle::orange_tier()));
        assert_eq!(vip_item_style(&state, &weak_aura), Some(SlotVisualStyle::orange_tier()));

        // Tier 2: >=20% SD or HP or KI -> Gold
        for (opt_id, param) in [(50, 20), (77, 25), (103, 20), (147, 30)] {
            let strong_costume = ItemEntry {
                template_id: 1806,
                options: vec![ItemOptionValue { option_id: opt_id, param }],
                ..Default::default()
            };
            assert_eq!(
                equipped_slot_style(5, &strong_costume, false),
                Some(SlotVisualStyle::gold_tier()),
                "opt {opt_id}={param}% must be Gold"
            );
            assert_eq!(
                vip_item_style(&state, &strong_costume),
                Some(SlotVisualStyle::gold_tier()),
            );
        }

        // Tier 3: Event items (#1814 Vạn Hồn Phiên or opt 174/164) -> Animated 7-color Rainbow
        let van_hon_phien = ItemEntry {
            template_id: 1814,
            options: vec![
                ItemOptionValue { option_id: 50, param: 15 },
                ItemOptionValue { option_id: 77, param: 15 },
                ItemOptionValue { option_id: 103, param: 15 },
            ],
            ..Default::default()
        };
        assert_eq!(
            equipped_slot_style(8, &van_hon_phien, false),
            Some(SlotVisualStyle::rainbow_prismatic())
        );
        assert_eq!(
            vip_item_style(&state, &van_hon_phien),
            Some(SlotVisualStyle::rainbow_prismatic())
        );

        let tagged_event = ItemEntry {
            template_id: 1806,
            options: vec![
                ItemOptionValue { option_id: 50, param: 35 },
                ItemOptionValue { option_id: 174, param: 2026 },
            ],
            ..Default::default()
        };
        assert_eq!(
            equipped_slot_style(5, &tagged_event, false),
            Some(SlotVisualStyle::rainbow_prismatic())
        );
    }

    #[test]
    fn full_five_piece_activation_set_upgrades_slots_to_animated_rainbow() {
        let piece = ItemEntry {
            options: vec![ItemOptionValue { option_id: 273, param: 0 }],
            ..Default::default()
        };
        // Partial (<5 matching) keeps individual set color
        assert_eq!(equipped_slot_style(0, &piece, false), activation_set_style(273));
        // Full 5 matching pieces switches all 5 set slots to 7-color animated Rainbow
        for slot in 0..5 {
            assert_eq!(
                equipped_slot_style(slot, &piece, true),
                Some(SlotVisualStyle::rainbow_prismatic())
            );
        }
    }
}
