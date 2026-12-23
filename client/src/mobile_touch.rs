use crate::{
    assets::AssetStore,
    gameplay::{interact_primary_target, select_nearest_target, use_senzu_bean},
    input::MovementInput,
    network::NetworkSession,
    protocol::build_use_bag_item,
    render::{FONT_RASTER_PX, UiController, toggle_panel},
    state::{ActivePanel, GameState},
    ui_text::{TextParams, draw_text_ex, measure_text},
};
use macroquad::prelude::*;
use std::collections::HashSet;
#[cfg(any(target_os = "android", test))]
use std::collections::HashMap;

/// Ordered input keeps a complete short tap and prevents a second finger
/// from taking over an in-progress menu drag.
#[cfg(any(target_os = "android", test))]
#[derive(Default)]
pub(crate) struct MenuTouch {
    owner: Option<(u64, bool)>,
    pub position: Vec2,
    pub pressed: bool,
    pub released: bool,
    pub down: bool,
    pub blocked_by_ime: bool,
    pub menu_events: Vec<Touch>,
    pub ime_events: Vec<Touch>,
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub gestures: TouchGestures,
}

#[cfg(any(target_os = "android", test))]
impl MenuTouch {
    pub(crate) fn start_frame(&mut self) {
        self.pressed = false;
        self.released = false;
        self.blocked_by_ime = self.owner.is_some_and(|(_, ime)| ime);
        self.menu_events.clear();
        self.ime_events.clear();
        self.gestures.start_frame();
    }

    pub(crate) fn update(&mut self, touch: Touch, ime_rect: Option<Rect>) {
        if touch.phase == TouchPhase::Started
            && self.owner.is_none()
            && !self.released
            && !self.blocked_by_ime
        {
            let ime = ime_rect.is_some_and(|rect| rect.contains(touch.position));
            self.owner = Some((touch.id, ime));
        }
        let Some((id, ime)) = self.owner else {
            return;
        };
        if id != touch.id {
            return;
        }

        let cancelled = touch.phase == TouchPhase::Cancelled;
        let ended = cancelled || touch.phase == TouchPhase::Ended;
        if ime {
            self.blocked_by_ime = true;
            self.ime_events.push(touch);
        } else {
            self.position = touch.position;
            self.pressed |= touch.phase == TouchPhase::Started;
            self.released |= touch.phase == TouchPhase::Ended;
            self.down = !ended;
            self.menu_events.push(touch);
        }
        if cancelled && !ime {
            self.pressed = false;
            self.released = false;
        }
        if ended {
            self.owner = None;
        }
    }
}

#[cfg(any(target_os = "android", test))]
#[derive(Default)]
pub(crate) struct TouchGestures {
    held: HashMap<u64, (Vec2, f32)>,
    released: HashMap<u64, (Vec2, Vec2, f32)>,
}

#[cfg(any(target_os = "android", test))]
impl TouchGestures {
    fn start_frame(&mut self) {
        self.released.clear();
    }

    pub(crate) fn update(&mut self, touch: Touch) {
        let Touch { id, phase, position } = touch;
        if phase == TouchPhase::Started {
            self.held.insert(id, (position, 0.0));
            self.released.remove(&id);
        } else if let Some((start, farthest)) = self.held.get_mut(&id) {
            *farthest = farthest.max(start.distance_squared(position));
            if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                if phase == TouchPhase::Ended {
                    self.released.insert(id, (*start, position, *farthest));
                }
                self.held.remove(&id);
            }
        }
    }

    pub(crate) fn released_in(&self, id: u64, rect: Rect) -> bool {
        self.released.get(&id).is_some_and(|(start, end, distance)| {
            *distance <= 36.0 && rect.contains(*start) && rect.contains(*end)
        })
    }

    pub(crate) fn was_tap(&self, id: u64) -> bool {
        self.released
            .get(&id)
            .is_some_and(|(_, _, distance)| *distance <= 36.0)
    }
}

#[cfg(target_os = "android")]
#[derive(Default)]
pub(crate) struct AndroidTouchEvents(pub Vec<Touch>);

#[cfg(target_os = "android")]
impl macroquad::miniquad::EventHandler for AndroidTouchEvents {
    fn update(&mut self) {}
    fn draw(&mut self) {}

    fn touch_event(&mut self, phase: macroquad::miniquad::TouchPhase, id: u64, x: f32, y: f32) {
        self.0.push(Touch {
            phase: phase.into(),
            id,
            position: vec2(x, y),
        });
    }
}

const MOUSE_TOUCH_ID: u64 = u64::MAX;
pub const ANALOG_RADIUS: f32 = 54.0;
const ANALOG_KNOB_RADIUS: f32 = 24.0;
const ANALOG_KNOB_MAX_TRAVEL: f32 = ANALOG_RADIUS - ANALOG_KNOB_RADIUS * 0.78;
const ANALOG_DEADZONE: f32 = 9.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoftKeyEvent {
    Char(char),
    Backspace,
    Submit,
    Close,
}

#[derive(Clone, Debug)]
pub struct MobileTouchState {
    pub analog_touch_id: Option<u64>,
    pub analog_center: Vec2,
    pub analog_knob: Vec2,
    pub analog_active: bool,
    pub movement: MovementInput,
    pub was_up: bool,
    pub fire_pressed: bool,
    pub focus_pressed: bool,
    pub soft_keyboard_shift: bool,
    pub soft_keyboard_hidden: bool,
    pub os_keyboard_open: bool,
    pub os_keyboard_dismissed: bool,
    pub skill_page: u8,
    pub seen_touch_ids: HashSet<u64>,
}

impl Default for MobileTouchState {
    fn default() -> Self {
        Self {
            analog_touch_id: None,
            analog_center: vec2(168.0, 396.0),
            analog_knob: vec2(168.0, 396.0),
            analog_active: false,
            movement: MovementInput::default(),
            was_up: false,
            fire_pressed: false,
            focus_pressed: false,
            soft_keyboard_shift: false,
            soft_keyboard_hidden: cfg!(any(target_os = "android", target_arch = "wasm32")),
            os_keyboard_open: false,
            os_keyboard_dismissed: false,
            skill_page: 0,
            seen_touch_ids: HashSet::new(),
        }
    }
}

impl MobileTouchState {
    pub fn reset_controls(&mut self) {
        self.analog_touch_id = None;
        self.analog_active = false;
        self.movement = MovementInput::default();
        self.was_up = false;
        self.fire_pressed = false;
        self.focus_pressed = false;
        self.seen_touch_ids.clear();
    }
}

/// Port of C# `GamePad.cs:116-198` 8-direction analog angle mapping.
#[must_use]
pub fn analog_vector_to_movement(dx: f32, dy: f32, was_up: bool) -> MovementInput {
    let dist = (dx * dx + dy * dy).sqrt();
    if dist <= ANALOG_DEADZONE {
        return MovementInput::default();
    }
    let angle = dy.atan2(dx).to_degrees().rem_euclid(360.0);
    let (left, right, up, down) =
        if !(20.0..340.0).contains(&angle) || (40.0..70.0).contains(&angle) {
            (false, true, false, false)
        } else if (70.0..=110.0).contains(&angle) {
            (false, false, false, true)
        } else if (110.0..=200.0).contains(&angle) {
            (true, false, false, false)
        } else if (200.0..250.0).contains(&angle) {
            (true, false, true, false)
        } else if (250.0..=290.0).contains(&angle) {
            (false, false, true, false)
        } else if (290.0..340.0).contains(&angle) {
            (false, true, true, false)
        } else {
            // 20..40 degrees: right-down diagonal favors right
            (false, true, false, false)
        };
    MovementInput::from_buttons(left, right, up, down, up && !was_up)
}

#[derive(Clone, Copy, Debug)]
pub struct MobileHudRects {
    pub analog_zone: Rect,
    pub analog_rest: Vec2,
    pub fire: Rect,
    pub fire_hit: Rect,
    pub focus: Rect,
    pub focus_hit: Rect,
    pub beans: Rect,
    pub beans_hit: Rect,
    /// Bottom-left `[J, K, L]` circular fast-map buttons cleanly above the joystick.
    pub map_buttons: [Rect; 3],
    /// Bottom-center `[A, F, E, G, N, I, -, =]` circular shortcut buttons above the 5 skill slots.
    pub center_shortcuts: [Rect; 8],
    /// Right-side 2×2 `[M, C, V, S]` circular action buttons cleanly above Focus.
    pub quick_buttons: [Rect; 4],
    /// Bottom-center 5 square skill slots directly beneath `center_shortcuts`.
    pub skill_slots: [Rect; 5],
}

/// Computes the dynamic joystick center when a finger first touches down inside the
/// movement zone: centers directly under the player's thumb (clamped only against
/// extreme screen borders so the thumb starts in the neutral deadzone with zero drift).
#[must_use]
pub(crate) fn floating_analog_center(pos: Vec2, analog_zone: Rect, sw: f32, sh: f32) -> Vec2 {
    let min_x = 20.0_f32;
    let max_x = (analog_zone.right() - 12.0).min(sw - 20.0).max(min_x);
    let min_y = analog_zone.y.max(20.0);
    let max_y = (sh - 20.0).max(min_y);
    vec2(pos.x.clamp(min_x, max_x), pos.y.clamp(min_y, max_y))
}

/// Returns true when a touch represents a newly initiated tap, including ultra-fast
/// 1-frame Android taps where `ACTION_DOWN` + `ACTION_UP` coalesce into `TouchPhase::Ended`.
#[must_use]
pub(crate) fn is_fresh_touch(id: u64, phase: TouchPhase, prev: &HashSet<u64>) -> bool {
    matches!(phase, TouchPhase::Started)
        || (!prev.contains(&id) && !matches!(phase, TouchPhase::Cancelled))
}

#[must_use]
pub fn mobile_hud_rects(sw: f32, sh: f32) -> MobileHudRects {
    // 1. Bottom-left circular Analog Joystick visual rest (shifted slightly right)
    // + [J] [K] [L] row neatly above it.
    let analog_x = (96.0 + (sw - 800.0).max(0.0) * 0.06).clamp(96.0, 118.0);
    let analog_rest = vec2(analog_x, (sh - 66.0).max(160.0));

    let jkl_d = 36.0_f32;
    let jkl_gap = 8.0_f32;
    let jkl_total_w = jkl_d * 3.0 + jkl_gap * 2.0;
    let jkl_x0 = (analog_x - jkl_total_w * 0.5).max(14.0);
    let jkl_y = (analog_rest.y - ANALOG_RADIUS - jkl_d - 12.0).max(176.0);
    let map_buttons = [
        Rect::new(jkl_x0, jkl_y, jkl_d, jkl_d),
        Rect::new(jkl_x0 + jkl_d + jkl_gap, jkl_y, jkl_d, jkl_d),
        Rect::new(jkl_x0 + (jkl_d + jkl_gap) * 2.0, jkl_y, jkl_d, jkl_d),
    ];

    // 2. Bottom-right Combat Cluster: Fire (corner), Beans (left of Fire), Focus (above Fire),
    // and 2x2 [M, C / V, S] circular buttons directly above Focus.
    let fire_sz = 76.0_f32;
    let fire = Rect::new(sw - fire_sz - 12.0, sh - fire_sz - 12.0, fire_sz, fire_sz);
    let fire_hit = Rect::new(fire.x - 8.0, fire.y - 8.0, fire.w + 20.0, fire.h + 20.0);

    let focus_sz = 52.0_f32;
    let focus = Rect::new(
        (fire.center().x - focus_sz * 0.5).round(),
        fire.y - focus_sz - 10.0,
        focus_sz,
        focus_sz,
    );
    let focus_hit = Rect::new(focus.x - 8.0, focus.y - 6.0, focus.w + 16.0, focus.h + 6.0);

    let beans_sz = 52.0_f32;
    let beans = Rect::new(
        fire.x - beans_sz - 14.0,
        sh - beans_sz - 14.0,
        beans_sz,
        beans_sz,
    );
    let beans_hit = Rect::new(beans.x - 6.0, beans.y - 6.0, beans.w + 8.0, beans.h + 20.0);

    let q_d = 38.0_f32;
    let q_gap = 8.0_f32;
    let q_right = sw - 12.0;
    let q_col0 = q_right - q_d * 2.0 - q_gap;
    let q_col1 = q_right - q_d;
    let q_row2_y = focus.y - q_d - 8.0;
    let q_row1_y = q_row2_y - q_d - q_gap;
    let quick_buttons = [
        Rect::new(q_col0, q_row1_y, q_d, q_d), // M (Mod)
        Rect::new(q_col1, q_row1_y, q_d, q_d), // C (Capsule)
        Rect::new(q_col0, q_row2_y, q_d, q_d), // V (Xmap)
        Rect::new(q_col1, q_row2_y, q_d, q_d), // S (Skill page 1-5 / 6-0)
    ];

    // 3. Bottom-center Cluster: 8 circular shortcuts [A, F, E, G, N, I, -, =]
    // directly above 5 square skill slots, centered cleanly between Joystick visual and Beans.
    let visual_left_clear = analog_x + ANALOG_RADIUS + 14.0;
    let right_clear = beans_hit.x - 10.0;
    let avail_w = (right_clear - visual_left_clear).max(260.0);

    let c_d = if avail_w < 344.0 {
        ((avail_w - 7.0 * 6.0) / 8.0).clamp(28.0, 36.0)
    } else {
        36.0
    };
    let c_gap = if avail_w < 344.0 { 6.0 } else { 8.0 };
    let c_total_w = c_d * 8.0 + c_gap * 7.0;
    let center_x = (sw * 0.5).clamp(
        visual_left_clear + c_total_w * 0.5,
        (right_clear - c_total_w * 0.5).max(visual_left_clear + c_total_w * 0.5),
    );
    let c_x0 = (center_x - c_total_w * 0.5).round();
    let slot_sz = 46.0_f32;
    let slot_gap = 10.0_f32;
    let slot_row_y = sh - slot_sz - 12.0;
    let c_y = slot_row_y - c_d - 10.0;
    let center_shortcuts = std::array::from_fn(|idx| {
        Rect::new(c_x0 + idx as f32 * (c_d + c_gap), c_y, c_d, c_d)
    });

    let slots_total_w = slot_sz * 5.0 + slot_gap * 4.0;
    let slot_x0 = (center_x - slots_total_w * 0.5).round();
    let skill_slots = std::array::from_fn(|idx| {
        Rect::new(
            slot_x0 + idx as f32 * (slot_sz + slot_gap),
            slot_row_y,
            slot_sz,
            slot_sz,
        )
    });

    // 4. Bottom-left joystick touch zone (+56% wider horizontally vs original; +30% over v12)
    // while stopping cleanly before [J, K, L] and the bottom-center shortcut bar.
    let analog_top = (analog_rest.y - ANALOG_RADIUS - 10.0)
        .max(jkl_y + jkl_d + 4.0)
        .min(sh);
    let center_left_edge = center_shortcuts[0].x.min(skill_slots[0].x);
    let analog_zone_right = ((analog_x + ANALOG_RADIUS + 18.0) * 1.56)
        .min(center_left_edge - 8.0)
        .max(analog_x + ANALOG_RADIUS + 18.0);
    let analog_zone = Rect::new(
        0.0,
        analog_top,
        analog_zone_right,
        (sh - analog_top).max(0.0),
    );

    MobileHudRects {
        analog_zone,
        analog_rest,
        fire,
        fire_hit,
        focus,
        focus_hit,
        beans,
        beans_hit,
        map_buttons,
        center_shortcuts,
        quick_buttons,
        skill_slots,
    }
}

/// Renders a sleek glossy NRO orange circular shortcut button (matching the reference
/// mobile layout in Ngọc Rồng Chill's signature orange palette; shifts to glowing
/// emerald-green when an auto toggle is active, or bright golden-orange when pressed).
pub fn draw_orange_circle_button(
    ui: &UiController,
    rect: Rect,
    label: &str,
    font_size: f32,
    active: bool,
    pressed: bool,
) {
    let c = rect.center();
    let r = rect.w.min(rect.h) * 0.5;
    // Soft grounding shadow
    draw_circle(c.x, c.y + 1.5, r, Color::from_rgba(32, 14, 4, 115));
    // Outer rim (warm golden ring when active toggle is ON, dark espresso rim otherwise)
    let rim_col = if active {
        Color::from_rgba(255, 232, 92, 255)
    } else {
        Color::from_rgba(72, 28, 6, 245)
    };
    draw_circle(c.x, c.y, r, rim_col);
    // Main glossy fill
    let body_r = (r - 1.8).max(4.0);
    let body_col = if pressed {
        Color::from_rgba(255, 152, 34, 255)
    } else if active {
        Color::from_rgba(36, 174, 72, 245)
    } else {
        Color::from_rgba(232, 102, 16, 242)
    };
    draw_circle(c.x, c.y, body_r, body_col);
    // Inner warm upper highlight for 3D glossy bubble depth
    let sheen_col = if pressed {
        Color::from_rgba(255, 218, 128, 140)
    } else if active {
        Color::from_rgba(128, 244, 154, 115)
    } else {
        Color::from_rgba(255, 186, 86, 125)
    };
    draw_circle(c.x, c.y - body_r * 0.16, body_r * 0.72, sheen_col);
    // Subtle crisp top specular crescent dot
    draw_ellipse(
        c.x,
        c.y - body_r * 0.56,
        body_r * 0.44,
        body_r * 0.17,
        0.0,
        Color::from_rgba(255, 248, 224, 96),
    );
    // Crisp bold centered white letter with espresso drop shadow
    draw_label_centered(
        ui,
        label,
        c + vec2(0.5, 1.2),
        font_size,
        Color::from_rgba(52, 20, 4, 230),
    );
    draw_label_centered(ui, label, c, font_size, WHITE);
}

/// Checks whether any non-joystick touch (or mouse fallback when no touches exist)
/// tapped inside `rect`. Enables reliable multi-touch on HUD widgets like skill slots,
/// chat button, and profile bar even while holding the left analog joystick.
pub fn non_analog_tap_in_rect(
    ui: &UiController,
    state: &GameState,
    rect: Rect,
    on_release: bool,
) -> (bool, bool) {
    if !ui.is_input_enabled() {
        return (false, false);
    }
    let raw_touches = touches();
    if !raw_touches.is_empty() {
        let mut held = false;
        let mut tapped = false;
        for t in &raw_touches {
            if Some(t.id) == state.mobile_touch.analog_touch_id {
                continue;
            }
            let pos = ui.screen_to_ui(t.position);
            if rect.contains(pos) {
                ui.capture_all_pointer();
                if !matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                    held = true;
                }
                let triggered = if on_release {
                    matches!(t.phase, TouchPhase::Ended) && ui.touch_released_in(t.id, rect)
                } else {
                    is_fresh_touch(t.id, t.phase, &state.mobile_touch.seen_touch_ids)
                };
                if triggered {
                    tapped = true;
                }
            }
        }
        (held, tapped)
    } else {
        let hovered = ui.pointer_in(rect);
        if hovered {
            ui.capture_all_pointer();
        }
        let active = hovered && ui.is_input_enabled();
        let held = active && is_mouse_button_down(MouseButton::Left);
        let tapped = active
            && if on_release {
                ui.pointer_tapped(rect)
            } else {
                is_mouse_button_pressed(MouseButton::Left)
            };
        (held, tapped)
    }
}

/// Renders an authentic Ngọc Rồng glossy rounded orange-with-border game button
/// using native `btn0left/mid/right` (and `btn1left/mid/right` when pressed).
pub fn draw_nro_orange_button(
    ui: &UiController,
    rect: Rect,
    label: &str,
    font_size: f32,
    pressed: bool,
) {
    let kind = if pressed {
        crate::render::NroBtnKind::Green
    } else {
        crate::render::NroBtnKind::Orange
    };
    ui.draw_nro_game_button(rect, label, font_size, kind, pressed);
}

/// Top overlay bar rect shown above the Android soft keyboard so typed text and
/// Send/Done actions stay large and visible while the full-screen menu stays un-squashed.
#[must_use]
pub fn android_ime_bar_rect(sw: f32) -> Rect {
    let w = (sw - 24.0).clamp(280.0, 760.0);
    Rect::new(((sw - w) * 0.5).floor(), 6.0, w, 44.0)
}

#[must_use]
pub fn pointer_in_android_ime_bar(sw: f32, os_keyboard_open: bool, ptr: Vec2) -> bool {
    cfg!(target_os = "android") && os_keyboard_open && android_ime_bar_rect(sw).contains(ptr)
}

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
#[repr(i32)]
#[derive(Clone, Copy)]
pub(crate) enum AndroidImeMode {
    Text,
    Number,
    Password,
}

#[cfg(target_os = "android")]
pub(crate) fn set_android_ime_mode(mode: AndroidImeMode) {
    use std::sync::atomic::Ordering;
    ANDROID_IME_MODE.store(mode as i32, Ordering::Relaxed);
}

#[cfg(target_os = "android")]
static ANDROID_IME_MODE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
#[cfg(target_os = "android")]
static ANDROID_IME_DISMISSED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "android")]
pub(crate) fn android_ime_mode() -> i32 {
    ANDROID_IME_MODE.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(target_os = "android")]
pub(crate) fn note_android_ime_dismissed() {
    ANDROID_IME_DISMISSED.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(target_os = "android")]
pub(crate) fn take_android_ime_dismissed() -> bool {
    ANDROID_IME_DISMISSED.swap(false, std::sync::atomic::Ordering::Relaxed)
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn nro_keyboard_show(open: i32, mode: i32);
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn nro_keyboard_crate_version() -> i32 {
    1
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn sync_browser_keyboard(state: &GameState, want_open: bool, mode: AndroidImeMode) {
    let show = want_open && !state.mobile_touch.os_keyboard_dismissed;
    // The browser creates and shows an input, then waits for a direct user tap.
    unsafe { nro_keyboard_show(i32::from(show), mode as i32) }
}

/// Syncs Android/iOS soft keyboard visibility whenever text input opens or closes.
pub fn sync_os_keyboard(state: &mut GameState, want_open: bool) {
    if !want_open {
        state.mobile_touch.os_keyboard_dismissed = false;
    }
    let effective = want_open && !state.mobile_touch.os_keyboard_dismissed;
    if state.mobile_touch.os_keyboard_open != effective {
        state.mobile_touch.os_keyboard_open = effective;
        #[cfg(any(target_os = "android", target_os = "ios"))]
        macroquad::miniquad::window::show_keyboard(effective);
    }
}

/// Explicitly re-opens the native OS keyboard and restarts its IME composing state
/// when the user taps an input box or switches between text fields.
pub fn reopen_os_keyboard(state: &mut GameState) {
    state.mobile_touch.os_keyboard_dismissed = false;
    state.mobile_touch.os_keyboard_open = true;
    #[cfg(any(target_os = "android", target_os = "ios"))]
    macroquad::miniquad::window::show_keyboard(true);
}

/// Dismisses the native OS keyboard until the user taps a text field again.
pub fn dismiss_os_keyboard(state: &mut GameState) {
    state.mobile_touch.os_keyboard_dismissed = true;
    if state.mobile_touch.os_keyboard_open {
        state.mobile_touch.os_keyboard_open = false;
        #[cfg(any(target_os = "android", target_os = "ios"))]
        macroquad::miniquad::window::show_keyboard(false);
    }
}

fn draw_touch_tex(assets: &mut AssetStore, name: &str, rect: Rect) -> bool {
    if let Some(tex) = assets.game_texture(name) {
        draw_texture_ex(
            &tex.texture,
            rect.x,
            rect.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(rect.size()),
                ..Default::default()
            },
        );
        true
    } else {
        false
    }
}

fn draw_label_centered(ui: &UiController, label: &str, center: Vec2, size: f32, color: Color) {
    let font = ui.font_for_hud();
    let scale = ui.ui_font_scale(size, true);
    let m = measure_text(label, font, FONT_RASTER_PX, scale);
    draw_text_ex(
        label,
        (center.x - m.width * 0.5).round(),
        (center.y + size * 0.34).round(),
        TextParams {
            font,
            font_size: FONT_RASTER_PX,
            font_scale: scale,
            color,
            ..Default::default()
        },
    );
}

fn draw_shortcut_hint(ui: &UiController, label: &str, rect: Rect, width: f32) {
    let size = 13.0;
    let font = ui.font_for_hud();
    let scale = ui.ui_font_scale(size, true);
    let text_w = measure_text(label, font, FONT_RASTER_PX, scale).width;
    let w = text_w + 16.0;
    let x = (rect.center().x - w * 0.5).clamp(4.0, (width - w - 4.0).max(4.0));
    let hint = Rect::new(x, rect.y - 28.0, w, 22.0);
    draw_rectangle(hint.x, hint.y, hint.w, hint.h, Color::from_rgba(50, 25, 12, 240));
    draw_label_centered(ui, label, hint.center(), size, WHITE);
}

/// Renders and processes multi-touch Mobile controls (Analog Joystick, Fire, Focus, Quick Pills).
pub fn draw_mobile_combat_controls(
    ui: &UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let sw = ui.view_size().x;
    let sh = ui.view_size().y;
    let rects = mobile_hud_rects(sw, sh);

    if !state.mod_config.mobile_mode
        || state.active_panel != ActivePanel::None
        || state.player.dead
        || state.chat_input_open
        || state.typed_input.is_some()
        || state.modal_notice.is_some()
        || !ui.is_input_enabled()
    {
        state.mobile_touch.reset_controls();
        return;
    }

    // Collect active touch points in UI coordinates (multi-touch on mobile + mouse fallback on PC).
    let raw_touches = touches();
    let mut points: Vec<(u64, TouchPhase, Vec2)> = raw_touches
        .iter()
        .map(|t| (t.id, t.phase, ui.screen_to_ui(t.position)))
        .collect();
    if points.is_empty() {
        let p = ui.ui_pointer();
        if is_mouse_button_pressed(MouseButton::Left) {
            points.push((MOUSE_TOUCH_ID, TouchPhase::Started, p));
        } else if is_mouse_button_down(MouseButton::Left) {
            points.push((MOUSE_TOUCH_ID, TouchPhase::Moved, p));
        } else if is_mouse_button_released(MouseButton::Left) {
            points.push((MOUSE_TOUCH_ID, TouchPhase::Ended, p));
        }
    }

    // 1. Update Analog Joystick (dedicated touch ID so another finger can tap Fire/Focus/Beans/JKL simultaneously!)
    // Also detect newly arrived touches even when high-Hz Android touch digitizers coalesce
    // ACTION_DOWN + ACTION_MOVE into TouchPhase::Moved within the same frame.
    let mut next_seen = HashSet::with_capacity(points.len());
    for &(id, phase, _) in &points {
        if !matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            next_seen.insert(id);
        }
    }

    let mut analog_updated = false;
    let apply_analog_pos = |state: &mut GameState, pos: Vec2| {
        let delta = pos - state.mobile_touch.analog_center;
        let dist = delta.length();
        // Keep the visual thumb knob cleanly inside the circular outer ring while reading full direction.
        let visual_clamped = if dist > ANALOG_KNOB_MAX_TRAVEL {
            delta * (ANALOG_KNOB_MAX_TRAVEL / dist)
        } else {
            delta
        };
        state.mobile_touch.analog_knob = state.mobile_touch.analog_center + visual_clamped;
        let mov = analog_vector_to_movement(delta.x, delta.y, state.mobile_touch.was_up);
        state.mobile_touch.was_up = mov.vertical < 0.0;
        state.mobile_touch.movement = mov;
        state.mobile_touch.analog_active = true;
    };

    if let Some(active_id) = state.mobile_touch.analog_touch_id {
        if let Some((_, phase, pos)) = points.iter().find(|(id, _, _)| *id == active_id) {
            if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                state.mobile_touch.analog_touch_id = None;
                state.mobile_touch.analog_active = false;
            } else {
                apply_analog_pos(state, *pos);
                analog_updated = true;
                ui.capture_all_pointer();
            }
        } else {
            state.mobile_touch.analog_touch_id = None;
            state.mobile_touch.analog_active = false;
        }
    } else {
        for &(id, phase, pos) in &points {
            let active_touch = !matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled);
            let fresh = is_fresh_touch(id, phase, &state.mobile_touch.seen_touch_ids);
            let in_jkl = rects.map_buttons.iter().any(|r| r.contains(pos));
            let in_grab = !in_jkl && rects.analog_zone.contains(pos);
            let slid_onto_ring = !in_jkl && pos.distance(rects.analog_rest) <= ANALOG_RADIUS + 8.0;
            if active_touch && ((fresh && in_grab) || slid_onto_ring) {
                // Floating joystick: place the center directly under the player's finger
                // on initial touch so there is zero accidental movement until they slide.
                state.mobile_touch.analog_center =
                    floating_analog_center(pos, rects.analog_zone, sw, sh);
                state.mobile_touch.analog_touch_id = Some(id);
                state.mobile_touch.was_up = false;
                apply_analog_pos(state, pos);
                analog_updated = true;
                ui.capture_all_pointer();
                break;
            }
        }
    }
    if !analog_updated {
        state.mobile_touch.analog_center = rects.analog_rest;
        state.mobile_touch.analog_knob = rects.analog_rest;
        state.mobile_touch.movement = MovementInput::default();
        state.mobile_touch.was_up = false;
    }

    // 2. Render sleek circular NRO Orange Analog Joystick (translucent charcoal ring + glossy orange knob)
    let center = state.mobile_touch.analog_center;
    draw_circle(
        center.x,
        center.y,
        ANALOG_RADIUS,
        Color::from_rgba(24, 20, 16, 142),
    );
    draw_circle_lines(
        center.x,
        center.y,
        ANALOG_RADIUS,
        2.0,
        Color::from_rgba(58, 28, 10, 205),
    );
    draw_circle_lines(
        center.x,
        center.y,
        ANALOG_RADIUS - 2.0,
        1.2,
        Color::from_rgba(255, 174, 72, 95),
    );
    let mov = state.mobile_touch.movement;
    let arrow_off = ANALOG_RADIUS - 12.0;
    let arrow_sz = 6.5;
    let active_col = Color::from_rgba(255, 218, 76, 245);
    if mov.horizontal < 0.0 {
        draw_triangle(
            vec2(center.x - arrow_off - arrow_sz, center.y),
            vec2(center.x - arrow_off + arrow_sz * 0.5, center.y - arrow_sz),
            vec2(center.x - arrow_off + arrow_sz * 0.5, center.y + arrow_sz),
            active_col,
        );
    }
    if mov.horizontal > 0.0 {
        draw_triangle(
            vec2(center.x + arrow_off + arrow_sz, center.y),
            vec2(center.x + arrow_off - arrow_sz * 0.5, center.y - arrow_sz),
            vec2(center.x + arrow_off - arrow_sz * 0.5, center.y + arrow_sz),
            active_col,
        );
    }
    if mov.vertical < 0.0 {
        draw_triangle(
            vec2(center.x, center.y - arrow_off - arrow_sz),
            vec2(center.x - arrow_sz, center.y - arrow_off + arrow_sz * 0.5),
            vec2(center.x + arrow_sz, center.y - arrow_off + arrow_sz * 0.5),
            active_col,
        );
    }
    if mov.vertical > 0.0 {
        draw_triangle(
            vec2(center.x, center.y + arrow_off + arrow_sz),
            vec2(center.x - arrow_sz, center.y + arrow_off - arrow_sz * 0.5),
            vec2(center.x + arrow_sz, center.y + arrow_off - arrow_sz * 0.5),
            active_col,
        );
    }

    let knob_c = state.mobile_touch.analog_knob;
    draw_circle(
        knob_c.x,
        knob_c.y + 1.5,
        ANALOG_KNOB_RADIUS,
        Color::from_rgba(24, 10, 2, 120),
    );
    draw_circle(
        knob_c.x,
        knob_c.y,
        ANALOG_KNOB_RADIUS,
        Color::from_rgba(78, 30, 6, 245),
    );
    draw_circle(
        knob_c.x,
        knob_c.y,
        ANALOG_KNOB_RADIUS - 2.0,
        if state.mobile_touch.analog_active {
            Color::from_rgba(255, 146, 28, 245)
        } else {
            Color::from_rgba(236, 106, 18, 238)
        },
    );
    draw_circle(
        knob_c.x,
        knob_c.y - ANALOG_KNOB_RADIUS * 0.16,
        ANALOG_KNOB_RADIUS * 0.72,
        Color::from_rgba(255, 198, 98, 130),
    );
    draw_ellipse(
        knob_c.x,
        knob_c.y - ANALOG_KNOB_RADIUS * 0.54,
        ANALOG_KNOB_RADIUS * 0.44,
        ANALOG_KNOB_RADIUS * 0.18,
        0.0,
        Color::from_rgba(255, 248, 224, 115),
    );

    // 3. Multi-touch Fire, Focus, Beans, [J, K, L], [A, F, E, G, N, I, -, =], and [M, C, V, S]
    let mut fire_held = false;
    let mut fire_tap = false;
    let mut focus_held = false;
    let mut focus_tap = false;
    let mut beans_tap = false;
    let mut quick_tap: Option<usize> = None;
    let mut quick_held: Option<usize> = None;
    let mut map_tap: Option<usize> = None;
    let mut map_held: Option<usize> = None;
    let mut center_tap: Option<usize> = None;
    let mut center_held: Option<usize> = None;

    for &(id, phase, pos) in &points {
        if Some(id) == state.mobile_touch.analog_touch_id {
            continue;
        }
        let fresh = is_fresh_touch(id, phase, &state.mobile_touch.seen_touch_ids);
        let released = matches!(phase, TouchPhase::Ended);
        let released_in = |rect| {
            released
                && if id == MOUSE_TOUCH_ID {
                    ui.pointer_tapped(rect)
                } else {
                    ui.touch_released_in(id, rect)
                }
        };
        let held = !matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled);
        if rects.fire_hit.contains(pos) {
            ui.capture_all_pointer();
            if fresh {
                fire_tap = true;
            }
            if held {
                fire_held = true;
            }
        } else if rects.focus_hit.contains(pos) {
            ui.capture_all_pointer();
            if fresh {
                focus_tap = true;
            }
            if held {
                focus_held = true;
            }
        } else if !raw_touches.is_empty() && rects.beans_hit.contains(pos) {
            ui.capture_all_pointer();
            if fresh {
                beans_tap = true;
            }
        } else {
            let mut matched = false;
            for (idx, qrect) in rects.quick_buttons.iter().enumerate() {
                if qrect.contains(pos) {
                    ui.capture_all_pointer();
                    if released_in(*qrect) {
                        quick_tap = Some(idx);
                    }
                    if held {
                        quick_held = Some(idx);
                    }
                    matched = true;
                    break;
                }
            }
            if !matched {
                for (idx, mrect) in rects.map_buttons.iter().enumerate() {
                    if mrect.contains(pos) {
                        ui.capture_all_pointer();
                        if released_in(*mrect) {
                            map_tap = Some(idx);
                        }
                        if held {
                            map_held = Some(idx);
                        }
                        matched = true;
                        break;
                    }
                }
            }
            if !matched {
                for (idx, crect) in rects.center_shortcuts.iter().enumerate() {
                    if crect.contains(pos) {
                        ui.capture_all_pointer();
                        if released_in(*crect) {
                            center_tap = Some(idx);
                        }
                        if held {
                            center_held = Some(idx);
                        }
                        break;
                    }
                }
            }
        }
    }
    state.mobile_touch.seen_touch_ids = next_seen;

    state.mobile_touch.fire_pressed = fire_held || fire_tap;
    state.mobile_touch.focus_pressed = focus_held || focus_tap;

    let fire_tex = if fire_held || fire_tap {
        "mainImage/myTexture2dfirebtn1"
    } else {
        "mainImage/myTexture2dfirebtn0"
    };
    if !draw_touch_tex(assets, fire_tex, rects.fire) {
        let c = rects.fire.center();
        draw_circle(
            c.x,
            c.y,
            rects.fire.w * 0.48,
            if fire_held {
                Color::from_rgba(255, 138, 28, 240)
            } else {
                Color::from_rgba(226, 84, 18, 232)
            },
        );
        draw_circle_lines(c.x, c.y, rects.fire.w * 0.48, 2.5, Color::from_rgba(72, 28, 6, 245));
        draw_label_centered(ui, "ĐÁNH", c, 15.0, WHITE);
    }

    let focus_tex = if focus_held {
        "mainImage/myTexture2dfocus2"
    } else {
        "mainImage/myTexture2dfocus"
    };
    if !draw_touch_tex(assets, focus_tex, rects.focus) {
        let c = rects.focus.center();
        draw_circle(
            c.x,
            c.y,
            rects.focus.w * 0.48,
            if focus_held {
                Color::from_rgba(255, 148, 32, 240)
            } else {
                Color::from_rgba(232, 102, 16, 232)
            },
        );
        draw_circle_lines(c.x, c.y, rects.focus.w * 0.48, 2.0, Color::from_rgba(72, 28, 6, 245));
        draw_label_centered(ui, "↻", c, 18.0, WHITE);
    }

    let any_auto = state.mod_config.any_auto_active() || state.auto_stat.is_some();
    let quick_specs = [
        ("Mod", "Cài đặt Mod", false),
        ("Tàu", "Dùng Capsule", false),
        ("Xmap", "Di chuyển Xmap", state.mod_config.xmap_target.is_some()),
        ("Chiêu", "Đổi trang kỹ năng", state.mobile_touch.skill_page % 2 == 1),
    ];
    for (idx, (rect, (label, _, active))) in rects.quick_buttons.iter().zip(quick_specs).enumerate() {
        draw_orange_circle_button(
            ui,
            *rect,
            label,
            11.0,
            active,
            quick_tap == Some(idx) || quick_held == Some(idx),
        );
        if idx == 0 && any_auto {
            draw_circle(
                rect.right() - 6.0,
                rect.y + 6.0,
                4.0,
                Color::from_rgba(88, 255, 132, 255),
            );
            draw_circle_lines(
                rect.right() - 6.0,
                rect.y + 6.0,
                4.0,
                1.0,
                Color::from_rgba(24, 68, 24, 255),
            );
        }
    }

    let map_specs = [
        ("Trái", "Sang bản đồ bên trái"),
        ("Giữa", "Sang bản đồ ở giữa"),
        ("Phải", "Sang bản đồ bên phải"),
    ];
    for (idx, (rect, (label, _))) in rects.map_buttons.iter().zip(map_specs).enumerate() {
        draw_orange_circle_button(
            ui,
            *rect,
            label,
            11.0,
            false,
            map_tap == Some(idx) || map_held == Some(idx),
        );
    }

    let center_specs = [
        ("Auto", "Tự động đánh", state.mod_config.auto_ak),
        ("Khu", "Đổi khu vực", false),
        ("Quái", "Tàn sát quái", state.mod_config.auto_attack),
        ("GD", "Giao dịch mục tiêu", false),
        ("Nhặt", "Tự động nhặt đồ", state.mod_config.auto_pick),
        ("Túi", "Hành trang", false),
        ("-", "Giảm tốc độ game", false),
        ("+", "Tăng tốc độ game", state.mod_config.game_speed > 1.05),
    ];
    for (idx, (rect, (label, _, active))) in rects
        .center_shortcuts
        .iter()
        .zip(center_specs)
        .enumerate()
    {
        draw_orange_circle_button(
            ui,
            *rect,
            label,
            10.0,
            active,
            center_tap == Some(idx) || center_held == Some(idx),
        );
    }
    let hint = quick_held
        .map(|idx| (quick_specs[idx].1, rects.quick_buttons[idx]))
        .or_else(|| map_held.map(|idx| (map_specs[idx].1, rects.map_buttons[idx])))
        .or_else(|| center_held.map(|idx| (center_specs[idx].1, rects.center_shortcuts[idx])));
    if let Some((label, rect)) = hint {
        draw_shortcut_hint(ui, label, rect, sw);
    }

    // Execute taps
    if fire_tap {
        interact_primary_target(state, net);
    }
    if focus_tap {
        select_nearest_target(state);
    }
    if beans_tap {
        use_senzu_bean(state, net);
    }
    if let Some(dir) = map_tap {
        crate::xmap::load_map(state, net, dir as u8);
    }
    if let Some(idx) = quick_tap {
        match idx {
            0 => toggle_panel(state, net, ActivePanel::ModSettings), // M: Mod
            1 => {
                // C: Capsule
                let mut used = false;
                for &tpl_id in &[194_i16, 193] {
                    if let Some(slot) = state.player.inventory.iter().position(|s| {
                        s.as_ref()
                            .is_some_and(|item| item.template_id == tpl_id && item.quantity > 0)
                    }) {
                        if let Ok(slot_i8) = i8::try_from(slot) {
                            used = net.send(build_use_bag_item(slot_i8));
                            break;
                        }
                    }
                }
                if !used {
                    state.push_info_toast("Không có Capsule trong hành trang".to_owned());
                }
            }
            2 => {
                // V: Xmap (toggle/cancel)
                if state.mod_config.xmap_target.is_some() {
                    crate::xmap::finish_xmap(state, Some("Đã hủy Xmap".to_owned()));
                } else {
                    toggle_panel(state, net, ActivePanel::Xmap);
                }
            }
            3 => {
                // S: Skill page 1-5 / 6-0
                state.mobile_touch.skill_page = (state.mobile_touch.skill_page + 1) % 2;
                let msg = if state.mobile_touch.skill_page % 2 == 0 {
                    "Kỹ năng: Trang 1 (1-5)"
                } else {
                    "Kỹ năng: Trang 2 (6-0)"
                };
                state.push_info_toast(msg.to_owned());
            }
            _ => {}
        }
    }
    if let Some(idx) = center_tap {
        match idx {
            0 => {
                // A: Auto AK (Tự đánh)
                state.mod_config.auto_ak = !state.mod_config.auto_ak;
                state.push_info_toast(format!(
                    "Tự động đánh: {}",
                    if state.mod_config.auto_ak {
                        "[Bật]"
                    } else {
                        "[Tắt]"
                    }
                ));
            }
            1 => {
                // F: Đổi khu (ZoneList)
                toggle_panel(state, net, ActivePanel::ZoneList);
            }
            2 => {
                // E: Tàn sát quái
                state.mod_config.auto_attack = !state.mod_config.auto_attack;
                state.push_info_toast(format!(
                    "Tàn sát quái: {}",
                    if state.mod_config.auto_attack {
                        "[Bật]"
                    } else {
                        "[Tắt]"
                    }
                ));
            }
            3 => {
                // G: Giao dịch mục tiêu
                if let Some(player_id) = state.target.player_id {
                    crate::trade::invite(state, net, player_id);
                } else {
                    state.push_info_toast("Vui lòng chọn mục tiêu!".to_owned());
                }
            }
            4 => {
                // N: Auto nhặt
                state.mod_config.auto_pick = !state.mod_config.auto_pick;
                state.push_info_toast(format!(
                    "Auto nhặt: {}",
                    if state.mod_config.auto_pick {
                        "[Bật]"
                    } else {
                        "[Tắt]"
                    }
                ));
            }
            5 => {
                // I: Hành trang
                toggle_panel(state, net, ActivePanel::Inventory);
            }
            6 => {
                // -: Giảm tốc độ game
                state.mod_config.game_speed =
                    ((state.mod_config.game_speed - 0.5) * 2.0).round() * 0.5;
                state.mod_config.game_speed = state.mod_config.game_speed.clamp(1.0, 4.0);
                state.push_info_toast(format!("Tốc độ game: {:.1}x", state.mod_config.game_speed));
            }
            7 => {
                // =: Tăng tốc độ game
                state.mod_config.game_speed =
                    ((state.mod_config.game_speed + 0.5) * 2.0).round() * 0.5;
                state.mod_config.game_speed = state.mod_config.game_speed.clamp(1.0, 4.0);
                state.push_info_toast(format!("Tốc độ game: {:.1}x", state.mod_config.game_speed));
            }
            _ => {}
        }
    }
}

/// Built-in responsive virtual QWERTY + numeric keyboard for Mobile touchscreens (and PC Mobile-mode testing).
pub fn draw_soft_keyboard(
    ui: &UiController,
    state: &mut GameState,
    sw: f32,
    sh: f32,
    numeric_only: bool,
) -> Option<SoftKeyEvent> {
    if !state.mod_config.mobile_mode {
        return None;
    }
    let kb_w = sw.min(640.0);
    let kb_x = (sw - kb_w) * 0.5;
    let raw_touches = touches();
    let touch_released = |rect: Rect| -> bool {
        if !raw_touches.is_empty() {
            raw_touches.iter().any(|t| {
                matches!(t.phase, TouchPhase::Ended) && ui.touch_released_in(t.id, rect)
            })
        } else {
            ui.pointer_tapped(rect)
        }
    };

    if state.mobile_touch.soft_keyboard_hidden {
        let show_btn = Rect::new(sw - 118.0, sh - 38.0, 108.0, 30.0);
        if ui.pointer_in(show_btn) {
            ui.capture_all_pointer();
        }
        draw_nro_orange_button(ui, show_btn, "Bàn phím", 13.0, false);
        if touch_released(show_btn) {
            state.mobile_touch.soft_keyboard_hidden = false;
        }
        return None;
    }

    const NUM_ROWS: &[&[&str]] = &[
        &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
        &["Ẩn", "Xóa", "OK"],
    ];
    const UPPER_ROWS: &[&[&str]] = &[
        &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
        &["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
        &["A", "S", "D", "F", "G", "H", "J", "K", "L", "-"],
        &["SHIFT", "Z", "X", "C", "V", "B", "N", "M", "_", "⌫"],
        &["Ẩn", "Space", "OK"],
    ];
    const LOWER_ROWS: &[&[&str]] = &[
        &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
        &["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
        &["a", "s", "d", "f", "g", "h", "j", "k", "l", "-"],
        &["shift", "z", "x", "c", "v", "b", "n", "m", "_", "⌫"],
        &["Ẩn", "Space", "OK"],
    ];

    let kb_h = if numeric_only { 114.0 } else { 188.0 };
    let kb_y = sh - kb_h;
    let kb_rect = Rect::new(kb_x, kb_y, kb_w, kb_h);
    ui.capture_all_pointer();
    draw_rectangle(
        kb_rect.x,
        kb_rect.y,
        kb_rect.w,
        kb_rect.h,
        Color::from_rgba(22, 26, 34, 240),
    );
    draw_rectangle_lines(
        kb_rect.x,
        kb_rect.y,
        kb_rect.w,
        kb_rect.h,
        1.5,
        Color::from_rgba(120, 138, 162, 200),
    );

    let shift = state.mobile_touch.soft_keyboard_shift;
    let rows: &[&[&str]] = if numeric_only {
        NUM_ROWS
    } else if shift {
        UPPER_ROWS
    } else {
        LOWER_ROWS
    };

    let pad = 4.0;
    let row_count = rows.len() as f32;
    let row_h = ((kb_h - pad * (row_count + 1.0)) / row_count).max(26.0);
    let mut event = None;
    let key_weight = |k: &str| -> f32 {
        match k {
            "Space" => 4.2,
            "OK" | "Xóa" | "Ẩn" => 1.8,
            "shift" | "SHIFT" | "⌫" => 1.4,
            _ => 1.0,
        }
    };

    for (r_idx, &row) in rows.iter().enumerate() {
        let y = kb_y + pad + r_idx as f32 * (row_h + pad);
        let total_weight: f32 = row.iter().map(|&k| key_weight(k)).sum();
        let avail_w = kb_w - pad * (row.len() as f32 + 1.0);
        let mut cursor_x = kb_x + pad;

        for &label in row {
            let w = avail_w * (key_weight(label) / total_weight);
            let rect = Rect::new(cursor_x, y, w, row_h);
            cursor_x += w + pad;
            let hovered = ui.pointer_in(rect);
            let fill = match label {
                "OK" => Color::from_rgba(38, 134, 62, 240),
                "⌫" | "Xóa" => Color::from_rgba(148, 52, 46, 235),
                "Ẩn" => Color::from_rgba(72, 78, 92, 235),
                "SHIFT" => Color::from_rgba(196, 128, 34, 240),
                _ if hovered => Color::from_rgba(88, 102, 124, 245),
                _ => Color::from_rgba(52, 60, 74, 235),
            };
            draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
            draw_rectangle_lines(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                1.0,
                Color::from_rgba(150, 168, 192, 150),
            );
            let caption = if label == "⌫" { "Xóa" } else { label };
            draw_label_centered(ui, caption, rect.center(), 13.5, WHITE);

            if touch_released(rect) {
                match label {
                    "shift" | "SHIFT" => {
                        state.mobile_touch.soft_keyboard_shift =
                            !state.mobile_touch.soft_keyboard_shift;
                    }
                    "⌫" | "Xóa" => event = Some(SoftKeyEvent::Backspace),
                    "Space" => event = Some(SoftKeyEvent::Char(' ')),
                    "OK" => event = Some(SoftKeyEvent::Submit),
                    "Ẩn" => {
                        state.mobile_touch.soft_keyboard_hidden = true;
                        event = None;
                    }
                    s => {
                        if let Some(ch) = s.chars().next() {
                            event = Some(SoftKeyEvent::Char(ch));
                        }
                    }
                }
            }
        }
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(id: u64, phase: TouchPhase, x: f32, y: f32) -> Touch {
        Touch {
            id,
            phase,
            position: vec2(x, y),
        }
    }

    #[test]
    fn ordered_touch_keeps_fast_taps_and_owned_release() {
        let mut menu = MenuTouch::default();
        menu.start_frame();
        menu.update(touch(11, TouchPhase::Started, 31.0, 80.0), None);
        menu.update(touch(22, TouchPhase::Started, 300.0, 200.0), None);
        menu.update(touch(22, TouchPhase::Ended, 300.0, 200.0), None);
        assert!(menu.down);
        assert!(!menu.released);
        menu.update(touch(11, TouchPhase::Ended, 31.0, 80.0), None);
        assert!(menu.pressed && menu.released);
        assert_eq!(menu.menu_events.len(), 2);
        assert_eq!(menu.position, vec2(31.0, 80.0));
    }

    #[test]
    fn ime_owns_the_gesture_until_its_release() {
        let mut menu = MenuTouch::default();
        let bar = Some(Rect::new(10.0, 6.0, 600.0, 44.0));
        menu.update(touch(1, TouchPhase::Started, 150.0, 12.0), bar);
        assert!(menu.blocked_by_ime);
        assert!(menu.menu_events.is_empty());
        menu.start_frame();
        menu.update(touch(2, TouchPhase::Started, 170.0, 90.0), bar);
        menu.update(touch(1, TouchPhase::Ended, 160.0, 90.0), None);
        assert!(menu.blocked_by_ime);
        assert_eq!(menu.ime_events.len(), 1);
        assert!(menu.menu_events.is_empty());
        menu.start_frame();
        assert!(!menu.blocked_by_ime);
    }

    #[test]
    fn hud_shortcut_rejects_slide_in_and_drag_out_and_back() {
        let mut gestures = TouchGestures::default();
        let shortcut = Rect::new(40.0, 40.0, 36.0, 36.0);
        gestures.update(touch(1, TouchPhase::Started, 70.0, 60.0));
        gestures.update(touch(1, TouchPhase::Ended, 72.0, 59.0));
        assert!(gestures.released_in(1, shortcut));
        assert!(gestures.was_tap(1));
        gestures.update(touch(2, TouchPhase::Started, 10.0, 60.0));
        gestures.update(touch(2, TouchPhase::Ended, 60.0, 60.0));
        assert!(!gestures.released_in(2, shortcut));
        gestures.update(touch(3, TouchPhase::Started, 60.0, 60.0));
        gestures.update(touch(3, TouchPhase::Moved, 10.0, 60.0));
        gestures.update(touch(3, TouchPhase::Ended, 61.0, 60.0));
        assert!(!gestures.released_in(3, shortcut));
    }

    #[test]
    fn analog_joystick_deadzone_and_eight_directions_match_gamepad_cs() {
        // Inside deadzone -> neutral
        assert_eq!(
            analog_vector_to_movement(3.0, 2.0, false),
            MovementInput::default()
        );
        // Right
        let right = analog_vector_to_movement(40.0, 0.0, false);
        assert_eq!(right.horizontal, 1.0);
        assert_eq!(right.vertical, 0.0);
        assert!(!right.jump);
        // Left
        let left = analog_vector_to_movement(-40.0, 0.0, false);
        assert_eq!(left.horizontal, -1.0);
        assert_eq!(left.vertical, 0.0);
        // Up -> triggers jump on rising edge only
        let up_first = analog_vector_to_movement(0.0, -40.0, false);
        assert_eq!(up_first.vertical, -1.0);
        assert!(up_first.jump);
        let up_held = analog_vector_to_movement(0.0, -40.0, true);
        assert_eq!(up_held.vertical, -1.0);
        assert!(!up_held.jump);
        // Up-Right diagonal -> right + fly
        let up_right = analog_vector_to_movement(35.0, -35.0, false);
        assert_eq!(up_right.horizontal, 1.0);
        assert_eq!(up_right.vertical, -1.0);
        assert!(up_right.jump);
        // Down
        let down = analog_vector_to_movement(0.0, 40.0, false);
        assert_eq!(down.vertical, 1.0);
    }

    #[test]
    fn mobile_hud_layout_keeps_analog_and_fire_non_overlapping() {
        for (sw, sh) in [
            (800.0, 480.0),
            (871.0, 490.0),
            (960.0, 540.0),
            (1061.0, 490.0),
            (1089.0, 490.0),
        ] {
            let rects = mobile_hud_rects(sw, sh);
            assert!(!rects.analog_zone.overlaps(&rects.fire));
            assert!(!rects.fire.overlaps(&rects.focus));
            assert!(!rects.fire.overlaps(&rects.beans));
            assert!(!rects.focus.overlaps(&rects.beans));
            // [J, K, L] sit strictly ABOVE joystick and its touch zone on the left
            for m in rects.map_buttons {
                assert!(!m.overlaps(&rects.analog_zone));
                assert!(m.bottom() < rects.analog_rest.y - ANALOG_RADIUS);
                assert!(m.x >= 0.0 && m.right() <= sw && m.y >= 0.0 && m.bottom() <= sh);
            }
            // [M, C, V, S] sit cleanly ABOVE Focus on the right
            for q in rects.quick_buttons {
                assert!(!q.overlaps(&rects.fire));
                assert!(!q.overlaps(&rects.focus));
                assert!(!q.overlaps(&rects.beans));
                assert!(!q.overlaps(&rects.fire_hit));
                assert!(q.bottom() < rects.focus.y);
                assert!(q.x >= 0.0 && q.right() <= sw && q.y >= 0.0 && q.bottom() <= sh);
            }
            // [A, F, E, G, N, I, -, =] sit cleanly ABOVE the 5 skill slots and between joystick & beans
            for (idx, c) in rects.center_shortcuts.iter().enumerate() {
                assert!(!c.overlaps(&rects.analog_zone));
                assert!(!c.overlaps(&rects.beans_hit));
                assert!(!c.overlaps(&rects.fire_hit));
                assert!(c.x >= 0.0 && c.right() <= sw && c.y >= 0.0 && c.bottom() <= sh);
                for other in &rects.center_shortcuts[idx + 1..] {
                    assert!(!c.overlaps(other));
                }
                for slot in rects.skill_slots {
                    assert!(!c.overlaps(&slot));
                    assert!(c.bottom() < slot.y);
                }
            }
            for (idx, slot) in rects.skill_slots.iter().enumerate() {
                assert!(!slot.overlaps(&rects.analog_zone));
                assert!(!slot.overlaps(&rects.beans_hit));
                assert!(!slot.overlaps(&rects.fire_hit));
                assert!(slot.x >= 0.0 && slot.right() <= sw && slot.bottom() <= sh - 10.0);
                for other in &rects.skill_slots[idx + 1..] {
                    assert!(!slot.overlaps(other));
                }
            }
            assert!(rects.focus.center().y < rects.fire.center().y);
            assert!(rects.beans.center().x < rects.fire.center().x);
            assert!(rects.analog_rest.x - ANALOG_RADIUS >= 40.0);
            assert!(rects.analog_rest.y + ANALOG_RADIUS <= sh - 12.0);
            assert!(
                rects.analog_zone.w <= 300.0 && rects.analog_zone.y >= sh - 140.0,
                "joystick touch zone should stay tucked in the bottom-left corner so left-side NPCs remain tappable"
            );
            assert!(rects.fire.right() <= sw - 10.0 && rects.fire.bottom() <= sh - 10.0);
            assert!(rects.fire_hit.right() >= sw - 0.5 && rects.fire_hit.bottom() >= sh - 0.5);
            assert!(!rects.fire_hit.overlaps(&rects.focus));
            assert!(!rects.fire_hit.overlaps(&rects.beans));
        }
    }

    #[test]
    fn floating_joystick_centers_under_initial_finger_and_fast_taps_never_drop() {
        let rects = mobile_hud_rects(1089.0, 490.0);
        let touch = vec2(96.0, 410.0);
        let center = floating_analog_center(touch, rects.analog_zone, 1089.0, 490.0);
        assert_eq!(center, touch);
        // Zero movement immediately on initial touch-down
        let delta = touch - center;
        assert_eq!(
            analog_vector_to_movement(delta.x, delta.y, false),
            MovementInput::default()
        );
        // Sliding right from that floating center moves right immediately
        let mov = analog_vector_to_movement(30.0, 0.0, false);
        assert_eq!(mov.horizontal, 1.0);

        // Coalesced 1-frame Android tap (unseen ID arriving as Ended) still registers as fresh
        let empty = HashSet::new();
        assert!(is_fresh_touch(7, TouchPhase::Started, &empty));
        assert!(is_fresh_touch(7, TouchPhase::Moved, &empty));
        assert!(is_fresh_touch(7, TouchPhase::Ended, &empty));
        assert!(!is_fresh_touch(7, TouchPhase::Cancelled, &empty));
        let mut seen = HashSet::new();
        seen.insert(7);
        assert!(!is_fresh_touch(7, TouchPhase::Moved, &seen));
        assert!(!is_fresh_touch(7, TouchPhase::Ended, &seen));
    }
}
