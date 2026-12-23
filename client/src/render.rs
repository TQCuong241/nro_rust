use crate::{
    assets::{AssetStore, CHAR_INFO, GameTexture},
    gameplay::{
        enter_waypoint, interact_primary_target, interact_primary_target_skip_waypoint,
        move_to_click, select_skill_shortcut, submit_chat_or_command, use_senzu_bean,
    },
    network::NetworkSession,
    protocol::{
        build_buy_shop_item, build_change_zone, build_choose_capsule_map, build_clan_ask_join,
        build_clan_ask_pea, build_clan_chat, build_clan_donate, build_clan_invite,
        build_clan_join_decision, build_clan_leave, build_clan_member_list, build_clan_remote,
        build_consignment_bump, build_consignment_buy, build_consignment_claim,
        build_consignment_page, build_detailed_stats, build_enemy, build_friend,
        build_get_clan_flags, build_increase_point,
        build_open_intrinsic_menu, build_open_zone_list, build_pet_info, build_pet_status,
        build_radar_open, build_radar_toggle, build_request_bg_template, build_request_clan,
        build_request_icon, build_request_mob_template, build_revive, build_sale_item,
        build_search_clan, build_transfer_item,
    },
    state::{
        ActivePanel, GameState, ItemEntry, MapState, NpcSpriteKind, PetSkillSlot, ScreenMode,
        T_OUTSIDE, TILE_SIZE, format_compact_vi, format_number_vi,
    },
    ui_text::{Font, TextParams, draw_text_ex, measure_text},
    view::{UiView, WorldView, pointer_pixels, snap_to_pixel, top_left_camera, viewport_pixels},
};
use macroquad::prelude::*;
pub(crate) use crate::ui_text::FONT_RASTER_PX;

#[path = "summon_art.rs"]
mod summon_art;
#[path = "skh_dragon.rs"]
pub(crate) mod skh_dragon;
#[path = "hud_ui.rs"]
mod hud_ui;
#[path = "legacy_panels.rs"]
mod legacy_panels;
#[path = "login_ui.rs"]
mod login_ui;
#[path = "magic_tree_ui.rs"]
mod magic_tree_ui;
#[path = "panel_layout.rs"]
mod panel_layout;
#[path = "waypoint_ui.rs"]
mod waypoint_ui;
use login_ui::{render_create_char_screen, render_loading_screen, render_login_screen};
use std::cell::Cell;

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;

const INK: Color = Color::from_rgba(79, 48, 27, 255);
const PAPER: Color = Color::from_rgba(255, 229, 199, 255);
const MABU_EGG_WIDTH: i32 = 78;
const MABU_EGG_HEIGHT: i32 = 77;
const ACTOR_NAME_SIZE: u16 = 9;
const ACTOR_NAME_HEAD_GAP: f32 = 18.0;
const COMBAT_FLAG_NAME_GAP: f32 = 13.0;
const MAP_ITEM_BOTTOM_OFFSET: f32 = 3.0;
const SELECTED_MOB_NAME: Color = Color::from_rgba(255, 70, 65, 255);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum NroBtnKind {
    Orange,
    Green,
    Wood,
    Red,
}

fn draw_rounded_fill(rect: Rect, radius: f32, color: Color) {
    let r = radius.min(rect.w * 0.5).min(rect.h * 0.5).max(0.0);
    if rect.w <= 0.5 || rect.h <= 0.5 {
        return;
    }
    if r <= 0.5 {
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, color);
        return;
    }
    draw_rectangle(rect.x + r, rect.y, rect.w - r * 2.0, rect.h, color);
    draw_rectangle(rect.x, rect.y + r, rect.w, rect.h - r * 2.0, color);
    for c in [
        vec2(rect.x + r, rect.y + r),
        vec2(rect.right() - r, rect.y + r),
        vec2(rect.x + r, rect.bottom() - r),
        vec2(rect.right() - r, rect.bottom() - r),
    ] {
        draw_circle(c.x, c.y, r, color);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoginField {
    Username,
    Password,
    NewCharName,
    Endpoint,
    Registration(usize),
    AccountUsername,
    AccountPassword,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TapLayer {
    Screen,
    ItemPopup,
    Confirmation,
    TextForm,
    Notice,
}

pub struct UiController {
    pub font: Option<Font>,
    pub login_field: LoginField,
    login_editor: crate::text_edit::TextEditor,
    login_editor_field: Option<LoginField>,
    login_stage: Option<crate::login::LoginStage>,
    login_repeat: Option<(KeyCode, f64)>,
    login_clicked_caret: Cell<Option<usize>>,
    view: UiView,
    ui_frame: Rect,
    ui_scale: f32,
    pointer_captured: Cell<bool>,
    tab_tap: panel_layout::TabTap,
    tab_tap_view: Option<(ScreenMode, ActivePanel, TapLayer)>,
    tab_tap_scale: f32,
    #[cfg(target_os = "android")]
    android_touch_subscriber: Option<usize>,
    #[cfg(target_os = "android")]
    android_touch: crate::mobile_touch::MenuTouch,
    #[cfg(target_os = "android")]
    ime_tap: panel_layout::TabTap,
    #[cfg(target_os = "android")]
    ime_mouse_owned: bool,
    input_enabled: Cell<bool>,
    parchment_text: Cell<bool>,
    text_density: Cell<f32>,
    ui_offset: Cell<Vec2>,
    summon_art: Option<summon_art::Art>,
    skin_loaded: bool,
    skin_revision: u64,
    button_skin: [Option<GameTexture>; 6],
    popup_skin: Option<GameTexture>,
    login_logo: Option<GameTexture>,
    legacy_fonts: [Option<(Font, u16)>; 2],
    font_size_scales: [f32; 2],
    legacy_font_baselines: [Cell<Option<f32>>; 2],
    main_font_baseline: Cell<Option<f32>>,
    creation_scenes: [Option<MapState>; 3],
    creation_definitions: (usize, usize),
    world_pointer_down: bool,
    world_dragging_camera: bool,
    world_drag_start: Vec2,
    world_drag_anchor: Vec2,
    world_drag_cam_origin: Vec2,
    world_click: Option<(crate::clock::Instant, Vec2)>,
    fps_frames: u32,
    fps_seconds: f32,
    fps_value: f32,
    panel_ui: legacy_panels::PanelUi,
    login_ui: login_ui::LoginUi,
    game_notice_scroll: panel_layout::ScrollState,
    game_notice_text: String,
    item_confirmation_scroll: panel_layout::ScrollState,
    item_confirmation_text: String,
    typed_input_scroll: panel_layout::ScrollState,
    typed_input_focus: Option<usize>,
    typed_input_height: f32,
}

impl UiController {
    #[must_use]
    pub fn new(font: Option<Font>) -> Self {
        Self {
            font,
            login_field: LoginField::Username,
            login_editor: Default::default(),
            login_editor_field: None,
            login_stage: None,
            login_repeat: None,
            login_clicked_caret: Cell::new(None),
            ui_frame: Rect::default(),
            view: UiView::new(1024.0, 600.0),
            ui_scale: 1.0,
            pointer_captured: Cell::new(false),
            tab_tap: Default::default(),
            tab_tap_view: None,
            tab_tap_scale: 1.0,
            #[cfg(target_os = "android")]
            android_touch_subscriber: None,
            #[cfg(target_os = "android")]
            android_touch: Default::default(),
            #[cfg(target_os = "android")]
            ime_tap: Default::default(),
            #[cfg(target_os = "android")]
            ime_mouse_owned: false,
            input_enabled: Cell::new(true),
            parchment_text: Cell::new(false),
            text_density: Cell::new(1.0),
            ui_offset: Cell::new(Vec2::ZERO),
            summon_art: None,
            skin_loaded: false,
            skin_revision: 0,
            button_skin: std::array::from_fn(|_| None),
            popup_skin: None,
            login_logo: None,
            legacy_fonts: std::array::from_fn(|_| None),
            font_size_scales: [1.0; 2],
            legacy_font_baselines: [Cell::new(None), Cell::new(None)],
            main_font_baseline: Cell::new(None),
            creation_scenes: std::array::from_fn(|_| None),
            creation_definitions: (0, 0),
            world_pointer_down: false,
            world_dragging_camera: false,
            world_drag_start: Vec2::ZERO,
            world_drag_anchor: Vec2::ZERO,
            world_drag_cam_origin: Vec2::ZERO,
            world_click: None,
            fps_frames: 0,
            fps_seconds: 0.0,
            fps_value: 0.0,
            panel_ui: Default::default(),
            login_ui: Default::default(),
            game_notice_scroll: Default::default(),
            game_notice_text: String::new(),
            item_confirmation_scroll: Default::default(),
            item_confirmation_text: String::new(),
            typed_input_scroll: Default::default(),
            typed_input_focus: None,
            typed_input_height: 0.0,
        }
    }

    pub fn set_ui_scale(&mut self, scale: f32) {
        self.ui_scale = scale;
    }

    pub fn inspect_bag_item(&mut self, state: &mut GameState, slot: usize) -> bool {
        legacy_panels::inspect_bag_item(self, state, slot)
    }

    pub fn inspect_skill(&mut self, state: &mut GameState, template_id: i16) -> bool {
        legacy_panels::inspect_skill(self, state, template_id)
    }

    pub fn inspect_shop_offer(&mut self, state: &mut GameState, tab: usize, slot: usize) -> bool {
        legacy_panels::inspect_shop_offer(self, state, tab, slot)
    }

    pub fn scroll_panel_to(&mut self, state: &GameState, offset: f32) {
        self.panel_ui.enter(state.active_panel);
        self.panel_ui.scroll_to(offset);
    }

    pub(crate) fn view_size(&self) -> Vec2 {
        vec2(self.view.width, self.view.height)
    }

    pub(crate) fn ui_pointer(&self) -> Vec2 {
        self.pointer()
    }

    pub(crate) fn screen_to_ui(&self, p: Vec2) -> Vec2 {
        self.view.screen_to_ui(p - self.ui_frame.point())
    }

    fn full_view_size(&self) -> Vec2 {
        viewport_pixels() / self.view.scale
    }

    pub(crate) fn full_screen_rect(&self) -> Rect {
        let origin = self.ui_frame.point() / self.view.scale;
        let full = self.full_view_size();
        Rect::new(-origin.x, -origin.y, full.x, full.y)
    }

    pub(crate) fn is_input_enabled(&self) -> bool {
        self.input_enabled.get()
    }

    pub(crate) fn capture_all_pointer(&self) {
        self.pointer_captured.set(true);
    }

    pub(crate) fn pointer_in(&self, rect: Rect) -> bool {
        rect.contains(self.pointer())
    }

    pub(crate) fn font_for_hud(&self) -> Option<&Font> {
        self.legacy_fonts[1]
            .as_ref()
            .map(|(f, _)| f)
            .or(self.font.as_ref())
    }

    pub(crate) fn ui_font_scale(&self, size: f32, bold: bool) -> f32 {
        size * self.font_size_scales[usize::from(bold)] / f32::from(FONT_RASTER_PX)
    }

    pub(crate) fn font_baseline(&self, bold: bool, scale: f32) -> f32 {
        let idx = usize::from(bold);
        if let Some((font, _)) = self.legacy_fonts[idx].as_ref() {
            let base = self.legacy_font_baselines[idx].get().unwrap_or_else(|| {
                let offset = measure_text("Adg", Some(font), FONT_RASTER_PX, 1.0).offset_y;
                self.legacy_font_baselines[idx].set(Some(offset));
                offset
            });
            return base * scale;
        }
        let base = self.main_font_baseline.get().unwrap_or_else(|| {
            let offset = measure_text("Adg", self.font.as_ref(), FONT_RASTER_PX, 1.0).offset_y;
            self.main_font_baseline.set(Some(offset));
            offset
        });
        base * scale
    }

    fn prepare(&mut self, assets: &mut AssetStore, input_enabled: bool) {
        let viewport = viewport_pixels();
        #[cfg(target_os = "android")]
        let insets = crate::mobile_entry::safe_insets();
        #[cfg(not(target_os = "android"))]
        let insets = [0; 4];
        let frame = crate::view::safe_ui_rect(viewport, insets);
        if self.ui_frame != frame {
            self.tab_tap = Default::default();
            #[cfg(target_os = "android")]
            {
                self.android_touch = Default::default();
                self.ime_tap = Default::default();
                self.ime_mouse_owned = false;
            }
        }
        self.ui_frame = frame;
        self.view = UiView::with_scale(frame.w, frame.h, self.ui_scale);
        self.fps_frames += 1;
        self.fps_seconds += get_frame_time();
        if self.fps_seconds >= 0.25 {
            self.fps_value = self.fps_frames as f32 / self.fps_seconds;
            self.fps_frames = 0;
            self.fps_seconds = 0.0;
        }
        self.pointer_captured.set(false);
        self.login_clicked_caret.set(None);
        self.input_enabled.set(input_enabled);
        self.parchment_text.set(false);
        if !self.skin_loaded || self.skin_revision != assets.revision {
            self.creation_scenes = std::array::from_fn(|_| None);
            for (index, name) in [
                "btn0left",
                "btn0mid",
                "btn0right",
                "btn1left",
                "btn1mid",
                "btn1right",
            ]
            .iter()
            .enumerate()
            {
                self.button_skin[index] = assets.game_texture(&format!("mainImage/{name}"));
            }
            self.popup_skin = assets.game_texture("mainImage/myTexture2dimgPopup");
            self.login_logo = assets.game_texture("mainImage/logo1");
            let fonts = [assets.load_ui_font(false), assets.load_ui_font(true)];
            self.font_size_scales = fonts
                .each_ref()
                .map(|font| font.as_ref().map_or(1.0, |(_, _, scale)| *scale));
            self.legacy_fonts = fonts.map(|font| font.map(|(font, size, _)| (font, size)));
            self.legacy_font_baselines = [Cell::new(None), Cell::new(None)];
            self.main_font_baseline.set(None);
            self.skin_loaded = true;
            self.skin_revision = assets.revision;
        }
        self.set_camera();
    }

    fn set_camera(&self) {
        self.set_camera_offset(Vec2::ZERO);
    }

    fn set_camera_offset(&self, offset: Vec2) {
        let offset = offset + self.ui_frame.point() / self.view.scale;
        self.ui_offset.set(offset);
        let size = self.full_view_size();
        let mut camera = top_left_camera(size.x, size.y);
        camera.target -= offset;
        set_camera(&camera);
        self.text_density.set(self.view.scale.max(1.0));
    }

    fn pointer(&self) -> Vec2 {
        #[cfg(target_os = "android")]
        if self.android_touch.down || self.android_touch.released {
            return self.screen_to_ui(self.android_touch.position);
        }
        self.screen_to_ui(pointer_pixels())
    }

    fn capture_pointer(&self, rect: Rect) -> bool {
        let hovered = rect.contains(self.pointer());
        if hovered {
            self.pointer_captured.set(true);
        }
        hovered && self.input_enabled.get()
    }

    #[cfg(target_os = "android")]
    fn read_android_input(&mut self, ime_open: bool) {
        use macroquad::input::utils::{register_input_subscriber, repeat_all_miniquad_input};
        let subscriber = *self
            .android_touch_subscriber
            .get_or_insert_with(register_input_subscriber);
        let mut events = crate::mobile_touch::AndroidTouchEvents::default();
        repeat_all_miniquad_input(&mut events, subscriber);
        let ime_rect = ime_open.then(|| {
            let bar = crate::mobile_touch::android_ime_bar_rect(self.view.width);
            Rect::new(
                self.ui_frame.x + bar.x * self.view.scale,
                self.ui_frame.y + bar.y * self.view.scale,
                bar.w * self.view.scale,
                bar.h * self.view.scale,
            )
        });
        self.android_touch.start_frame();
        for touch in events.0 {
            let position = self.screen_to_ui(touch.position);
            self.android_touch.gestures.update(Touch {
                position,
                ..touch.clone()
            });
            self.android_touch.update(touch, ime_rect);
        }
        self.ime_tap.start_frame();
        for touch in &self.android_touch.ime_events {
            let position = self.screen_to_ui(touch.position);
            self.ime_tap.update(
                panel_layout::TapPointer::Touch(touch.id),
                touch.phase,
                position,
            );
        }
        if touches().is_empty() {
            let position = pointer_pixels();
            let ui_position = self.screen_to_ui(position);
            if is_mouse_button_pressed(MouseButton::Left)
                && ime_rect.is_some_and(|rect| rect.contains(position))
            {
                self.ime_mouse_owned = true;
                self.ime_tap.update(
                    panel_layout::TapPointer::Mouse,
                    TouchPhase::Started,
                    ui_position,
                );
            }
            if self.ime_mouse_owned {
                self.android_touch.blocked_by_ime = true;
                let phase = if is_mouse_button_released(MouseButton::Left) {
                    TouchPhase::Ended
                } else if is_mouse_button_down(MouseButton::Left) {
                    TouchPhase::Moved
                } else {
                    TouchPhase::Cancelled
                };
                self.ime_tap.update(
                    panel_layout::TapPointer::Mouse,
                    phase,
                    ui_position,
                );
                self.ime_mouse_owned = phase == TouchPhase::Moved;
            }
        }
        if self.android_touch.blocked_by_ime {
            self.input_enabled.set(false);
            self.capture_all_pointer();
        }
    }

    #[cfg(target_os = "android")]
    fn owned_touch_input(&self) -> Option<panel_layout::ScrollInput> {
        let touch = &self.android_touch;
        if !touch.down && touch.menu_events.is_empty() && touches().is_empty() {
            return None;
        }
        let fast_drag = touch.pressed
            && touch.released
            && touch
                .menu_events
                .last()
                .is_some_and(|ended| !touch.gestures.was_tap(ended.id));
        Some(panel_layout::ScrollInput {
            pointer: self.screen_to_ui(touch.position),
            pressed: touch.pressed && !fast_drag,
            down: touch.down,
            released: touch.released && !fast_drag,
            dt: get_frame_time(),
            ..Default::default()
        })
    }

    fn track_tab_tap(&mut self, state: &GameState, had_notice: bool) {
        use panel_layout::TapPointer;

        let layer = if had_notice {
            TapLayer::Notice
        } else if state.typed_input.is_some() {
            TapLayer::TextForm
        } else if state.pending_item_confirmation.is_some() || state.pending_bag_discard.is_some() {
            TapLayer::Confirmation
        } else if state.item_dialog_open {
            TapLayer::ItemPopup
        } else {
            TapLayer::Screen
        };
        let context = (state.screen, state.active_panel, layer);
        if self.tab_tap_view != Some(context)
            || self.tab_tap_scale != self.view.scale
            || !self.input_enabled.get()
        {
            self.tab_tap = Default::default();
            self.tab_tap_view = Some(context);
            self.tab_tap_scale = self.view.scale;
        }
        self.tab_tap.start_frame();
        if !self.input_enabled.get() {
            return;
        }

        #[cfg(target_os = "android")]
        if self.owned_touch_input().is_some() {
            for touch in &self.android_touch.menu_events {
                let position = self.screen_to_ui(touch.position);
                self.tab_tap.update(
                    TapPointer::Touch(touch.id),
                    touch.phase,
                    position,
                );
            }
            return;
        }
        let touches = touches();
        match touches.as_slice() {
            [touch] => {
                let position = self.screen_to_ui(touch.position);
                self.tab_tap.update(TapPointer::Touch(touch.id), touch.phase, position);
            }
            [] => {
                let position = self.pointer();
                let (wheel_x, wheel_y) = mouse_wheel();
                if wheel_x != 0.0 || wheel_y != 0.0 {
                    self.tab_tap.update(TapPointer::Mouse, TouchPhase::Cancelled, position);
                    return;
                }
                if is_mouse_button_pressed(MouseButton::Left) {
                    self.tab_tap.update(TapPointer::Mouse, TouchPhase::Started, position);
                }
                let phase = if is_mouse_button_released(MouseButton::Left) {
                    TouchPhase::Ended
                } else if is_mouse_button_down(MouseButton::Left) {
                    TouchPhase::Moved
                } else {
                    TouchPhase::Cancelled
                };
                self.tab_tap.update(TapPointer::Mouse, phase, position);
            }
            _ => self.tab_tap = Default::default(),
        }
    }

    pub(crate) fn pointer_tapped(&self, rect: Rect) -> bool {
        let ratio = self.view.scale / self.tab_tap_scale;
        let rect = Rect::new(rect.x * ratio, rect.y * ratio, rect.w * ratio, rect.h * ratio);
        let tapped = self.input_enabled.get() && self.tab_tap.take_in(rect);
        if tapped {
            self.pointer_captured.set(true);
        }
        tapped
    }

    pub(crate) fn touch_released_in(&self, id: u64, rect: Rect) -> bool {
        #[cfg(target_os = "android")]
        return self.android_touch.gestures.released_in(id, rect);
        #[cfg(not(target_os = "android"))]
        {
            let _ = id;
            self.pointer_tapped(rect)
        }
    }

    fn keyboard_owns_pointer(&self) -> bool {
        #[cfg(target_os = "android")]
        return self.android_touch.blocked_by_ime;
        #[cfg(not(target_os = "android"))]
        false
    }

    fn centered_text(&self, text: &str, x: f32, y: f32, size: u16, color: Color) {
        let scale = self.ui_font_scale(f32::from(size), false);
        let width = measure_text(text, self.font.as_ref(), FONT_RASTER_PX, scale).width;
        self.draw_txt(text, (x - width * 0.5).round(), y.round(), size, color);
    }

    fn outlined_text(&self, text: &str, x: f32, y: f32, size: u16, color: Color) {
        self.draw_outlined_label(text, x, y, size, color, false);
    }

    fn actor_name(&self, text: &str, x: f32, y: f32, color: Color) {
        self.draw_outlined_label(text, x, y, ACTOR_NAME_SIZE, color, true);
    }

    fn draw_outlined_label(&self, text: &str, x: f32, y: f32, size: u16, color: Color, bold: bool) {
        let density = self.text_density.get();
        let font = if bold { self.font_for_hud() } else { self.font.as_ref() };
        let scale = self.ui_font_scale(f32::from(size), bold);
        let width = measure_text(text, font, FONT_RASTER_PX, scale).width;
        let origin = snap_to_pixel(vec2(x - width * 0.5, y), density);
        let edge = 1.0 / density;
        for (offset, ink) in [
            (vec2(-edge, 0.0), BLACK),
            (vec2(edge, 0.0), BLACK),
            (vec2(0.0, -edge), BLACK),
            (vec2(0.0, edge), BLACK),
            (Vec2::ZERO, color),
        ] {
            let position = origin + offset;
            draw_text_ex(
                text,
                position.x,
                position.y,
                TextParams {
                    font,
                    font_size: FONT_RASTER_PX,
                    font_scale: scale,
                    color: ink,
                },
            );
        }
    }

    fn panel(&self, rect: Rect) {
        draw_rectangle(
            rect.x + 3.0,
            rect.y + 4.0,
            rect.w,
            rect.h,
            Color::from_rgba(43, 26, 12, 80),
        );
        draw_rectangle(
            rect.x + 10.0,
            rect.y + 10.0,
            rect.w - 20.0,
            rect.h - 20.0,
            PAPER,
        );
        if let Some(skin) = &self.popup_skin {
            let edge = 16.0;
            let source_edge = skin.texture.width();
            for (frame, destination) in [
                (0, Rect::new(rect.x, rect.y, edge, edge)),
                (
                    1,
                    Rect::new(rect.x + edge, rect.y, rect.w - 2.0 * edge, edge),
                ),
                (2, Rect::new(rect.right() - edge, rect.y, edge, edge)),
                (
                    3,
                    Rect::new(rect.x, rect.y + edge, edge, rect.h - 2.0 * edge),
                ),
                (
                    4,
                    Rect::new(
                        rect.right() - edge,
                        rect.y + edge,
                        edge,
                        rect.h - 2.0 * edge,
                    ),
                ),
                (5, Rect::new(rect.x, rect.bottom() - edge, edge, edge)),
                (
                    6,
                    Rect::new(
                        rect.x + edge,
                        rect.bottom() - edge,
                        rect.w - 2.0 * edge,
                        edge,
                    ),
                ),
                (
                    7,
                    Rect::new(rect.right() - edge, rect.bottom() - edge, edge, edge),
                ),
            ] {
                draw_texture_ex(
                    &skin.texture,
                    destination.x,
                    destination.y,
                    WHITE,
                    DrawTextureParams {
                        source: Some(Rect::new(
                            0.0,
                            frame as f32 * source_edge,
                            source_edge,
                            source_edge,
                        )),
                        dest_size: Some(destination.size()),
                        ..Default::default()
                    },
                );
            }
        } else {
            draw_rectangle(rect.x, rect.y, rect.w, rect.h, PAPER);
            draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 2.0, INK);
        }
    }

    pub fn draw_txt(&self, text: &str, x: f32, y: f32, size: u16, color: Color) {
        let density = self.text_density.get();
        let color = if self.parchment_text.get() {
            if color == WHITE || color == LIGHTGRAY {
                INK
            } else if color == GOLD || color == YELLOW {
                Color::from_rgba(122, 65, 21, 255)
            } else if color == GRAY {
                Color::from_rgba(134, 108, 78, 255)
            } else {
                color
            }
        } else {
            color
        };
        let position = snap_to_pixel(vec2(x, y), density);
        draw_text_ex(
            text,
            position.x,
            position.y,
            TextParams {
                font: self.font.as_ref(),
                font_size: FONT_RASTER_PX,
                font_scale: self.ui_font_scale(f32::from(size), false),
                color,
                ..Default::default()
            },
        );
    }

    /// Renders an authentic Ngọc Rồng glossy rounded 3D game button background.
    /// Uses native `btn0left/mid/right` (Orange) and `btn1left/mid/right` (Green) 3-slice
    /// textures when loaded, with a pixel-faithful rounded glossy fallback matching `myTexture2dbtnl`.
    pub(crate) fn draw_nro_btn_bg(&self, rect: Rect, kind: NroBtnKind, highlighted: bool) {
        let r = (rect.h * 0.28).clamp(5.0, 10.0);
        // Subtle warm drop shadow
        draw_rounded_fill(
            Rect::new(rect.x + 1.0, rect.y + 1.8, rect.w, rect.h),
            r,
            Color::from_rgba(38, 16, 5, 95),
        );

        let skin_offset = match kind {
            NroBtnKind::Orange => Some(0usize),
            NroBtnKind::Green => Some(3usize),
            NroBtnKind::Wood | NroBtnKind::Red => None,
        };
        if let Some(offset) = skin_offset {
            if let [Some(left), Some(middle), Some(right)] = &self.button_skin[offset..offset + 3] {
                let cap = (rect.h * left.texture.width() / left.texture.height())
                    .min(rect.w * 0.36)
                    .max(4.0);
                let tint = if highlighted {
                    Color::from_rgba(255, 250, 236, 255)
                } else {
                    WHITE
                };
                for (texture, destination) in [
                    (&left.texture, Rect::new(rect.x, rect.y, cap, rect.h)),
                    (
                        &middle.texture,
                        Rect::new(rect.x + cap, rect.y, (rect.w - cap * 2.0).max(0.0), rect.h),
                    ),
                    (
                        &right.texture,
                        Rect::new(rect.right() - cap, rect.y, cap, rect.h),
                    ),
                ] {
                    if destination.w <= 0.0 {
                        continue;
                    }
                    draw_texture_ex(
                        texture,
                        destination.x,
                        destination.y,
                        tint,
                        DrawTextureParams {
                            dest_size: Some(destination.size()),
                            ..Default::default()
                        },
                    );
                }
                if highlighted {
                    draw_rounded_fill(
                        Rect::new(rect.x + 2.5, rect.y + 2.0, (rect.w - 5.0).max(0.0), (rect.h * 0.38).max(2.0)),
                        (r - 2.0).max(2.0),
                        Color::from_rgba(255, 255, 230, 52),
                    );
                }
                return;
            }
        }

        // Pixel-faithful rounded glossy NRO bevel matching `myTexture2dbtnl` / `myTexture2dbtnlf`
        let (border, rim, body_top, body_bot, shine) = match kind {
            NroBtnKind::Orange => (
                Color::from_rgba(88, 22, 12, 255),
                if highlighted {
                    Color::from_rgba(255, 240, 172, 255)
                } else {
                    Color::from_rgba(252, 218, 128, 255)
                },
                if highlighted {
                    Color::from_rgba(248, 168, 52, 255)
                } else {
                    Color::from_rgba(236, 146, 40, 255)
                },
                if highlighted {
                    Color::from_rgba(222, 118, 28, 255)
                } else {
                    Color::from_rgba(208, 102, 26, 255)
                },
                Color::from_rgba(255, 214, 96, 140),
            ),
            NroBtnKind::Green => (
                Color::from_rgba(44, 84, 30, 255),
                if highlighted {
                    Color::from_rgba(218, 255, 218, 255)
                } else {
                    Color::from_rgba(186, 246, 192, 255)
                },
                if highlighted {
                    Color::from_rgba(104, 218, 120, 255)
                } else {
                    Color::from_rgba(84, 198, 102, 255)
                },
                if highlighted {
                    Color::from_rgba(68, 182, 86, 255)
                } else {
                    Color::from_rgba(58, 168, 76, 255)
                },
                Color::from_rgba(196, 255, 202, 130),
            ),
            NroBtnKind::Wood => (
                Color::from_rgba(116, 72, 24, 255),
                if highlighted {
                    Color::from_rgba(255, 248, 230, 255)
                } else {
                    Color::from_rgba(255, 240, 212, 255)
                },
                if highlighted {
                    Color::from_rgba(252, 232, 194, 255)
                } else {
                    Color::from_rgba(244, 222, 184, 255)
                },
                if highlighted {
                    Color::from_rgba(234, 202, 150, 255)
                } else {
                    Color::from_rgba(226, 194, 144, 255)
                },
                Color::from_rgba(255, 252, 238, 145),
            ),
            NroBtnKind::Red => (
                Color::from_rgba(92, 20, 14, 255),
                if highlighted {
                    Color::from_rgba(255, 206, 188, 255)
                } else {
                    Color::from_rgba(248, 178, 154, 255)
                },
                if highlighted {
                    Color::from_rgba(232, 82, 62, 255)
                } else {
                    Color::from_rgba(210, 62, 44, 255)
                },
                if highlighted {
                    Color::from_rgba(186, 44, 30, 255)
                } else {
                    Color::from_rgba(168, 36, 24, 255)
                },
                Color::from_rgba(255, 190, 164, 125),
            ),
        };
        draw_rounded_fill(rect, r, border);
        let rim_rect = Rect::new(rect.x + 1.5, rect.y + 1.5, (rect.w - 3.0).max(0.0), (rect.h - 3.0).max(0.0));
        draw_rounded_fill(rim_rect, (r - 1.2).max(2.0), rim);
        let body = Rect::new(rect.x + 2.8, rect.y + 3.0, (rect.w - 5.6).max(0.0), (rect.h - 5.8).max(0.0));
        draw_rounded_fill(body, (r - 2.2).max(2.0), body_bot);
        draw_rounded_fill(
            Rect::new(body.x, body.y, body.w, (body.h * 0.56).max(2.0)),
            (r - 2.2).max(2.0),
            body_top,
        );
        draw_rounded_fill(
            Rect::new(body.x + 2.5, body.y + 1.5, (body.w - 5.0).max(0.0), (body.h * 0.28).clamp(2.5, 6.0)),
            (r * 0.45).max(1.5),
            shine,
        );
    }

    /// Draws centered crisp bold single- or multi-line (`\n`) text inside an NRO button,
    /// auto-shrinking font size cleanly if needed so captions never clip.
    pub(crate) fn draw_nro_btn_label(&self, rect: Rect, label: &str, max_size: f32, dark_ink: bool) {
        let font = self.font_for_hud();
        let parts: Vec<&str> = label.split('\n').map(str::trim).filter(|s| !s.is_empty()).collect();
        if parts.is_empty() {
            return;
        }
        let max_w = (rect.w - 10.0).max(16.0);
        let max_h = (rect.h - 5.0).max(10.0);
        let mut size = max_size.min(max_h / (parts.len() as f32 * 1.05));
        while size > 8.5 {
            let scale = self.ui_font_scale(size, true);
            let widest = parts
                .iter()
                .map(|p| measure_text(p, font, FONT_RASTER_PX, scale).width)
                .fold(0.0_f32, f32::max);
            if widest <= max_w {
                break;
            }
            size -= 0.75;
        }
        let scale = self.ui_font_scale(size, true);
        let line_h = size * 1.12;
        let block_h = parts.len() as f32 * line_h;
        let baseline = self.font_baseline(true, scale);
        let start_y = rect.center().y - block_h * 0.5;
        let (shadow_col, main_col) = if dark_ink {
            (
                Color::from_rgba(255, 248, 226, 175),
                Color::from_rgba(68, 32, 8, 255),
            )
        } else {
            (Color::from_rgba(74, 28, 6, 235), WHITE)
        };
        let density = self.text_density.get();
        for (idx, part) in parts.iter().enumerate() {
            let w = measure_text(part, font, FONT_RASTER_PX, scale).width;
            let x = rect.center().x - w * 0.5;
            let y = start_y + idx as f32 * line_h + baseline - size * 0.08;
            let sp = snap_to_pixel(vec2(x + 1.0, y + 1.0), density);
            draw_text_ex(
                part,
                sp.x,
                sp.y,
                TextParams {
                    font,
                    font_size: FONT_RASTER_PX,
                    font_scale: scale,
                    color: shadow_col,
                    ..Default::default()
                },
            );
            let p = snap_to_pixel(vec2(x, y), density);
            draw_text_ex(
                part,
                p.x,
                p.y,
                TextParams {
                    font,
                    font_size: FONT_RASTER_PX,
                    font_scale: scale,
                    color: main_col,
                    ..Default::default()
                },
            );
        }
    }

    pub(crate) fn draw_nro_game_button(
        &self,
        rect: Rect,
        label: &str,
        font_size: f32,
        kind: NroBtnKind,
        pressed: bool,
    ) {
        self.draw_nro_btn_bg(rect, kind, pressed);
        self.draw_nro_btn_label(rect, label, font_size, kind == NroBtnKind::Wood);
    }

    fn draw_button(&self, rect: Rect, label: &str, fill: Color) -> bool {
        let hovered = self.capture_pointer(rect);
        let pressed = hovered && is_mouse_button_down(MouseButton::Left);
        let is_danger = fill.r > 0.55 && fill.g < 0.30 && fill.b < 0.30;
        let is_positive = fill.g > 0.45 && fill.r < 0.35;
        let kind = if is_danger {
            NroBtnKind::Red
        } else if is_positive || pressed {
            NroBtnKind::Green
        } else {
            NroBtnKind::Orange
        };
        self.draw_nro_btn_bg(rect, kind, hovered || pressed);
        self.draw_nro_btn_label(rect, label, 15.0, false);
        hovered
    }

    pub fn button(&self, rect: Rect, label: &str, fill: Color) -> bool {
        self.draw_button(rect, label, fill);
        self.pointer_tapped(rect)
    }

    fn tab_button(&self, rect: Rect, label: &str, fill: Color) -> bool {
        self.draw_button(rect, label, fill);
        self.pointer_tapped(rect)
    }
}

pub fn render_and_handle_ui(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let had_notice = state.modal_notice.is_some();
    let in_time_transport =
        state.screen == ScreenMode::Game && state.transport.time_transport.is_some();
    ui.prepare(
        assets,
        state.modal_notice.is_none()
            && !state.login.waiting()
            && !(state.screen == ScreenMode::Game && state.map.is_loading)
            && !in_time_transport,
    );
    #[cfg(target_os = "android")]
    {
        if crate::mobile_touch::take_android_ime_dismissed() {
            ui.panel_ui.trade_amount_focused = false;
            ui.panel_ui.clan.chat_focused = false;
            ui.panel_ui.clan.search_focused = false;
            ui.panel_ui.clan.create_name_focused = false;
            ui.panel_ui.clan.editing_slogan = false;
            ui.panel_ui.blur_boss_radar();
            crate::mobile_touch::dismiss_os_keyboard(state);
        }
        ui.read_android_input(state.mobile_touch.os_keyboard_open);
    }
    let render_input_enabled = ui.input_enabled.get();
    if (had_notice || in_time_transport || state.resources.busy()) && !ui.keyboard_owns_pointer() {
        ui.input_enabled.set(true);
    }
    ui.track_tab_tap(state, had_notice);
    ui.input_enabled.set(render_input_enabled);
    if state.resources.busy() {
        ui.input_enabled
            .set(state.modal_notice.is_none() && !ui.keyboard_owns_pointer());
        login_ui::render_resource_screen(ui, state, assets, net);
    } else {
        match state.screen {
            ScreenMode::Login => render_login_screen(ui, state, assets, net),
            ScreenMode::CreateChar => render_create_char_screen(ui, state, assets, net),
            ScreenMode::Loading => render_loading_screen(ui, state, assets, net),
            ScreenMode::Game => render_game_screen(ui, state, assets, net),
        }
    }

    if in_time_transport {
        ui.input_enabled.set(state.modal_notice.is_none() && !ui.keyboard_owns_pointer());
        render_time_transport_overlay(ui, state, assets, net);
    }

    if state.screen == ScreenMode::Game && state.map.is_loading {
        login_ui::render_map_wait(ui, assets);
    }

    if let Some(notice) = state.modal_notice.clone() {
        ui.input_enabled.set(had_notice && !ui.keyboard_owns_pointer());
        if state.screen != ScreenMode::Game {
            login_ui::render_notice(ui, state, assets, &notice);
        } else {
            let sw = ui.view.width;
            let sh = ui.view.height;
            if ui.game_notice_text != notice {
                ui.game_notice_text = notice.clone();
                ui.game_notice_scroll.set_offset(0.0);
            }
            let screen = ui.full_screen_rect();
            draw_rectangle(screen.x, screen.y, screen.w, screen.h, Color::from_rgba(0, 0, 0, 165));
            let box_w = (sw - 32.0).clamp(280.0, 480.0);
            let text_pad_x = 22.0;
            let text_w = (box_w - text_pad_x * 2.0 - 8.0).max(160.0);
            let font_size: u16 = 16;
            let font_scale = ui.ui_font_scale(f32::from(font_size), false);
            let wrapped = crate::login::wrap_native_text(&notice, text_w, |segment| {
                measure_text(segment, ui.font.as_ref(), FONT_RASTER_PX, font_scale).width
            });
            let line_h = 22.0;
            let content_h = (wrapped.len().max(1) as f32) * line_h;
            let header_h = 46.0;
            let footer_h = 54.0;
            let max_box_h = (sh - 40.0).max(150.0);
            let box_h = (header_h + content_h + footer_h + 12.0).clamp(160.0, max_box_h);
            let box_rect = Rect::new(
                ((sw - box_w) * 0.5).floor(),
                ((sh - box_h) * 0.5).floor(),
                box_w,
                box_h,
            );
            ui.panel(box_rect);
            ui.parchment_text.set(true);
            ui.centered_text("THÔNG BÁO", box_rect.center().x, box_rect.y + 30.0, 20, GOLD);
            let text_area = Rect::new(
                box_rect.x + text_pad_x,
                box_rect.y + header_h,
                box_rect.w - text_pad_x * 2.0,
                (box_rect.h - header_h - footer_h).max(line_h),
            );
            let scroll_input = legacy_panels::input(ui, false);
            ui.game_notice_scroll
                .update(text_area, content_h, false, scroll_input);
            if had_notice {
                if is_key_pressed(KeyCode::PageDown) || is_key_pressed(KeyCode::Down) {
                    ui.game_notice_scroll
                        .set_offset(ui.game_notice_scroll.offset + line_h * 3.0);
                }
                if is_key_pressed(KeyCode::PageUp) || is_key_pressed(KeyCode::Up) {
                    ui.game_notice_scroll
                        .set_offset((ui.game_notice_scroll.offset - line_h * 3.0).max(0.0));
                }
            }
            let scroll_offset = ui.game_notice_scroll.offset;
            legacy_panels::clip(ui, Some(text_area));
            for (idx, line) in wrapped.iter().enumerate() {
                let baseline_y = text_area.y + 16.0 + (idx as f32) * line_h - scroll_offset;
                if baseline_y + line_h < text_area.y || baseline_y - line_h > text_area.bottom() {
                    continue;
                }
                ui.draw_txt(line, text_area.x, baseline_y, font_size, WHITE);
            }
            legacy_panels::clip(ui, None);
            if content_h > text_area.h + 1.0 {
                let thumb_h = (text_area.h * text_area.h / content_h).max(18.0);
                let max_scroll = (content_h - text_area.h).max(1.0);
                let thumb_y = text_area.y
                    + (text_area.h - thumb_h) * (scroll_offset / max_scroll).clamp(0.0, 1.0);
                draw_rounded_fill(
                    Rect::new(box_rect.right() - 12.0, thumb_y, 4.0, thumb_h),
                    2.0,
                    Color::from_rgba(160, 88, 32, 210),
                );
            }
            let ok_w = if state.mod_config.mobile_mode {
                110.0
            } else {
                132.0
            };
            let ok_btn = Rect::new(
                box_rect.center().x - ok_w * 0.5,
                box_rect.bottom() - 44.0,
                ok_w,
                34.0,
            );
            let close_label = if state.mod_config.mobile_mode {
                "Đóng"
            } else {
                "Đóng (Enter)"
            };
            if ui.button(ok_btn, close_label, Color::from_rgba(160, 75, 25, 255))
                || (had_notice
                    && (is_key_pressed(KeyCode::Enter)
                        || is_key_pressed(KeyCode::KpEnter)
                        || is_key_pressed(KeyCode::Escape)))
            {
                state.modal_notice = None;
                ui.game_notice_text.clear();
                ui.game_notice_scroll.set_offset(0.0);
                crate::login::cancel_auto_reconnect(state);
            }
        }
    }
    #[cfg_attr(not(target_os = "android"), allow(unused_mut))]
    let want_kb = state.modal_notice.is_none() && (state.chat_input_open
        || state.typed_input.is_some()
        || (state.active_panel == ActivePanel::CapsuleMap && ui.panel_ui.capsule_has_keyboard())
        || (state.active_panel == ActivePanel::BossRadar
            && ui.panel_ui.wants_boss_radar_keyboard())
        || state.consignment_draft.is_some()
        || (state.active_panel == ActivePanel::Clan && ui.panel_ui.wants_clan_keyboard())
        || (state.active_panel == ActivePanel::Trade
            && state.trade.can_edit()
            && ui.panel_ui.trade_amount_focused)
        || state.screen == ScreenMode::CreateChar
        || (state.screen != ScreenMode::Game
            && matches!(
                state.login.stage,
                crate::login::LoginStage::Credentials
                    | crate::login::LoginStage::Registration
                    | crate::login::LoginStage::AccountEditor
                    | crate::login::LoginStage::Endpoint
            )));
    #[cfg(target_os = "android")]
    if want_kb && !state.mobile_touch.os_keyboard_dismissed {
        let mode = input_ime_mode(ui, state);
        let mode_changed = crate::mobile_touch::android_ime_mode() != mode as i32;
        crate::mobile_touch::set_android_ime_mode(mode);
        if mode_changed && state.mobile_touch.os_keyboard_open {
            crate::mobile_touch::reopen_os_keyboard(state);
        }
        let prev_view = ui.view;
        ui.view = UiView::with_scale(ui.ui_frame.w, ui.ui_frame.h, ui.ui_scale);
        ui.set_camera();
        let closed = draw_android_top_ime_bar(ui, state, net) || is_key_pressed(KeyCode::Enter);
        ui.view = prev_view;
        ui.set_camera();
        if closed {
            ui.panel_ui.trade_amount_focused = false;
            crate::mobile_touch::dismiss_os_keyboard(state);
        }
    }
    crate::mobile_touch::sync_os_keyboard(state, want_kb);
    #[cfg(target_arch = "wasm32")]
    crate::mobile_touch::sync_browser_keyboard(state, want_kb, input_ime_mode(ui, state));
    ui.parchment_text.set(false);
    if state.mod_config.show_fps && state.screen == ScreenMode::Game {
        draw_fps_badge(ui, state, assets, net);
    }
    set_default_camera();
}

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
fn input_ime_mode(ui: &UiController, state: &GameState) -> crate::mobile_touch::AndroidImeMode {
    use crate::mobile_touch::AndroidImeMode::{Number, Password, Text};

    if let Some(form) = &state.typed_input {
        return match form.fields.get(form.active_field).map(|field| field.kind) {
            Some(0) => Number,
            Some(2) => Password,
            _ => Text,
        };
    }
    if state.consignment_draft.is_some() || state.active_panel == ActivePanel::Trade {
        return Number;
    }
    if state.screen == ScreenMode::Login {
        return match ui.login_field {
            LoginField::Password | LoginField::AccountPassword | LoginField::Registration(8) => {
                Password
            }
            LoginField::Registration(0..=2) => Number,
            _ => Text,
        };
    }
    Text
}

/// Renders a crisp, full-width input bar pinned to the very top of the screen
/// whenever the native Android soft keyboard is open, so players always see
/// what they are typing (and can tap Gửi/Xong/Ẩn cleanly without squashing or
/// closing menus behind the keyboard). Returns `true` if the keyboard should close.
#[cfg(target_os = "android")]
fn draw_android_top_ime_bar(
    ui: &mut UiController,
    state: &mut GameState,
    net: &mut NetworkSession,
) -> bool {
    let bar = crate::mobile_touch::android_ime_bar_rect(ui.view.width);
    let (label, raw_text, is_secret, action_label): (&str, String, bool, &str) =
        if state.chat_input_open {
            ("Chat", state.chat_input.clone(), false, "Gửi")
        } else if state.active_panel == ActivePanel::Clan && ui.panel_ui.clan.chat_focused {
            ("Chat bang", ui.panel_ui.clan.chat_input.clone(), false, "Gửi")
        } else if state.active_panel == ActivePanel::Clan && ui.panel_ui.clan.search_focused {
            ("Tìm bang", ui.panel_ui.clan.search_query.clone(), false, "Tìm")
        } else if state.active_panel == ActivePanel::Clan && ui.panel_ui.clan.create_name_focused {
            ("Tên bang", ui.panel_ui.clan.create_name.clone(), false, "Xong")
        } else if state.active_panel == ActivePanel::Clan && ui.panel_ui.clan.editing_slogan {
            ("Khẩu hiệu", ui.panel_ui.clan.slogan_input.clone(), false, "Xong")
        } else if let Some(form) = state.typed_input.as_ref() {
            let idx = form.active_field.min(form.fields.len().saturating_sub(1));
            if let Some(field) = form.fields.get(idx) {
                (
                    field.label.as_str(),
                    field.value.clone(),
                    field.kind == 2,
                    "Xong",
                )
            } else {
                ("Nhập", String::new(), false, "Xong")
            }
        } else if state.screen == ScreenMode::CreateChar {
            ("Tên NV", state.new_char_name.clone(), false, "Xong")
        } else if state.screen != ScreenMode::Game {
            match ui.login_field {
                LoginField::Username => ("Tài khoản", state.username.clone(), false, "Tiếp"),
                LoginField::Password => ("Mật khẩu", state.password.clone(), true, "Xong"),
                LoginField::AccountUsername => (
                    "Tài khoản",
                    state.login.account_draft.username.clone(),
                    false,
                    "Tiếp",
                ),
                LoginField::AccountPassword => (
                    "Mật khẩu",
                    state.login.account_draft.password.clone(),
                    true,
                    "Xong",
                ),
                LoginField::Registration(idx) => {
                    let field_label = match idx {
                        7 => "Tài khoản",
                        8 => "Mật khẩu",
                        0 => "Ngày sinh",
                        1 => "Tháng sinh",
                        2 => "Năm sinh",
                        3 => "Địa chỉ",
                        4 => "CMND/HC",
                        5 => "Ngày cấp",
                        6 => "Nơi cấp",
                        _ => "Đăng ký",
                    };
                    (
                        field_label,
                        state.login.registration.get(idx).cloned().unwrap_or_default(),
                        idx == 8,
                        "Xong",
                    )
                }
                LoginField::Endpoint => (
                    "Máy chủ",
                    state.login.endpoint_input.clone(),
                    false,
                    "Xong",
                ),
                LoginField::NewCharName => ("Tên NV", state.new_char_name.clone(), false, "Xong"),
            }
        } else if let Some(draft) = state.consignment_draft.as_ref() {
            if draft.active_field == 1 {
                ("Số lượng", draft.qty_text.clone(), false, "Xong")
            } else {
                ("Giá bán", draft.price_text.clone(), false, "Xong")
            }
        } else if state.active_panel == ActivePanel::CapsuleMap
            && ui.panel_ui.capsule_has_keyboard()
        {
            ("Tìm map", ui.panel_ui.capsule_query.clone(), false, "Xong")
        } else if state.active_panel == ActivePanel::BossRadar
            && ui.panel_ui.wants_boss_radar_keyboard()
        {
            (
                "Tìm Boss",
                ui.panel_ui.boss_radar_query().to_owned(),
                false,
                "Xong",
            )
        } else if state.active_panel == ActivePanel::Trade {
            let label = if ui.panel_ui.trade_item_slot.is_some() { "Số lượng" } else { "Vàng GD" };
            (label, ui.panel_ui.trade_amount_input.clone(), false, "Xong")
        } else {
            ("Nhập", String::new(), false, "Xong")
        };

    // Warm NRO wood-chestnut IME bar with golden highlight border
    draw_rounded_fill(bar, 8.0, Color::from_rgba(76, 38, 12, 245));
    draw_rounded_fill(
        Rect::new(bar.x + 2.0, bar.y + 2.0, bar.w - 4.0, bar.h - 4.0),
        6.5,
        Color::from_rgba(128, 76, 30, 240),
    );

    let pad = 6.0;
    let label_w = 88.0;
    let action_w = 66.0;
    let hide_w = 54.0;
    let hide_btn = Rect::new(bar.right() - pad - hide_w, bar.y + pad, hide_w, bar.h - pad * 2.0);
    let action_btn = Rect::new(
        hide_btn.x - pad - action_w,
        bar.y + pad,
        action_w,
        bar.h - pad * 2.0,
    );
    let text_box = Rect::new(
        bar.x + pad + label_w,
        bar.y + pad,
        (action_btn.x - pad - (bar.x + pad + label_w)).max(80.0),
        bar.h - pad * 2.0,
    );

    // Label pill
    let lbl_font = ui.font_for_hud();
    let lbl_scale = ui.ui_font_scale(14.0, true);
    draw_text_ex(
        label,
        (bar.x + pad + 4.0).round(),
        (bar.center().y + 5.0).round(),
        TextParams {
            font: lbl_font,
            font_size: FONT_RASTER_PX,
            font_scale: lbl_scale,
            color: Color::from_rgba(255, 232, 136, 255),
            ..Default::default()
        },
    );

    // Warm parchment-white live text box
    draw_rounded_fill(text_box, 5.0, Color::from_rgba(92, 48, 14, 255));
    draw_rounded_fill(
        Rect::new(text_box.x + 1.5, text_box.y + 1.5, text_box.w - 3.0, text_box.h - 3.0),
        4.0,
        Color::from_rgba(255, 251, 242, 255),
    );
    let mut shown = if is_secret {
        "*".repeat(raw_text.chars().count())
    } else {
        raw_text
    };
    let max_chars = ((text_box.w - 18.0) / 8.5).floor().max(8.0) as usize;
    let char_count = shown.chars().count();
    if char_count > max_chars {
        shown = shown.chars().skip(char_count - max_chars).collect();
    }
    if ((get_time() * 2.0) as u64).is_multiple_of(2) {
        shown.push('|');
    }
    let txt_scale = ui.ui_font_scale(15.5, false);
    draw_text_ex(
        &shown,
        (text_box.x + 8.0).round(),
        (text_box.center().y + 5.5).round(),
        TextParams {
            font: ui.font.as_ref(),
            font_size: FONT_RASTER_PX,
            font_scale: txt_scale,
            color: Color::from_rgba(44, 22, 6, 255),
            ..Default::default()
        },
    );

    // Authentic NRO glossy action & hide buttons
    ui.draw_nro_game_button(action_btn, action_label, 13.5, NroBtnKind::Green, false);
    ui.draw_nro_game_button(hide_btn, "Ẩn", 13.5, NroBtnKind::Red, false);

    {
        if ui.ime_tap.take_in(action_btn) {
            if state.chat_input_open {
                let text = std::mem::take(&mut state.chat_input);
                state.close_chat();
                if !text.trim().is_empty() {
                    state.record_chat_history(&text);
                    submit_chat_or_command(state, net, &text);
                }
                return true;
            } else if state.active_panel == ActivePanel::Clan && ui.panel_ui.clan.chat_focused {
                if !ui.panel_ui.clan.chat_input.trim().is_empty() {
                    let msg_text = ui.panel_ui.clan.chat_input.trim().to_owned();
                    if let Ok(packet) = build_clan_chat(&msg_text) {
                        if net.send(packet) {
                            ui.panel_ui.clan.chat_input.clear();
                        }
                    }
                }
                ui.panel_ui.clan.chat_focused = false;
                return true;
            } else if state.active_panel == ActivePanel::Clan && ui.panel_ui.clan.search_focused {
                let query = ui.panel_ui.clan.search_query.trim().to_owned();
                if let Ok(packet) = build_search_clan(&query) {
                    let _ = net.send(packet);
                }
                ui.panel_ui.clan.search_focused = false;
                return true;
            } else if state.screen != ScreenMode::Game && ui.login_field == LoginField::Username {
                ui.login_field = LoginField::Password;
                crate::mobile_touch::reopen_os_keyboard(state);
                return false;
            } else if state.screen != ScreenMode::Game && ui.login_field == LoginField::AccountUsername {
                ui.login_field = LoginField::AccountPassword;
                crate::mobile_touch::reopen_os_keyboard(state);
                return false;
            }
            ui.panel_ui.clan.chat_focused = false;
            ui.panel_ui.clan.search_focused = false;
            ui.panel_ui.clan.create_name_focused = false;
            ui.panel_ui.clan.editing_slogan = false;
            ui.panel_ui.blur_boss_radar();
            return true;
        }
        if ui.ime_tap.take_in(hide_btn) {
            ui.panel_ui.clan.chat_focused = false;
            ui.panel_ui.clan.search_focused = false;
            ui.panel_ui.clan.create_name_focused = false;
            ui.panel_ui.clan.editing_slogan = false;
            ui.panel_ui.blur_boss_radar();
            return true;
        }
    }
    false
}

fn render_time_transport_overlay(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let Some(tt) = state.transport.time_transport.clone() else {
        return;
    };
    ui.set_camera();
    let sw = ui.view.width;
    let sh = ui.view.height;
    let is_sub = tt.transport_type == 1;
    let is_ring = tt.transport_type == 2;
    let bg = if is_sub {
        Color::from_rgba(14, 52, 92, 255)
    } else if is_ring {
        Color::from_rgba(24, 12, 46, 255)
    } else {
        Color::from_rgba(6, 10, 22, 255)
    };
    let screen = ui.full_screen_rect();
    draw_rectangle(screen.x, screen.y, screen.w, screen.h, bg);

    // Animated star / warp streaks matching C# TransportScr.cs
    let t = tt.ticks as f32;
    for i in 0..24 {
        let idx = i as f32;
        let speed = 7.0 + (idx * 3.1) % 14.0;
        let x = sw - ((idx * 97.3 + t * speed) % (sw + 60.0)) + 20.0;
        let y = ((idx + 0.5) / 24.0) * sh;
        let len = if i % 2 == 0 { 22.0 } else { 12.0 };
        let h = if i % 2 == 0 { 3.0 } else { 2.0 };
        let streak_col = if is_sub {
            Color::from_rgba(120, 224, 255, 195)
        } else if is_ring {
            Color::from_rgba(218, 152, 255, 205)
        } else if i % 3 == 0 {
            Color::from_rgba(110, 232, 255, 210)
        } else {
            Color::from_rgba(232, 240, 255, 185)
        };
        draw_rectangle(x, y, len, h, streak_col);
    }

    // Ship / time machine travelling across the center
    let ship_x = sw * (0.18 + 0.64 * tt.ship_progress);
    let ship_y = sh * 0.46 + (t * 0.12).sin() * 5.0;
    let glow_col = if is_ring {
        Color::from_rgba(195, 95, 255, 110)
    } else {
        Color::from_rgba(70, 215, 255, 105)
    };
    draw_circle(ship_x - 24.0, ship_y, 20.0, glow_col);
    draw_circle(ship_x - 36.0, ship_y, 11.0, Color::from_rgba(255, 224, 130, 120));

    let tex_candidates: &[&str] = if is_sub {
        &[
            "mainImage/taungam",
            "mainimage/taungam",
            "mainimage/myTexture2dmaybay1",
        ]
    } else {
        &[
            "mainImage/myTexture2dfutherShip",
            "mainimage/myTexture2dfutherShip",
            "mainimage/myTexture2dmaybay4a",
            "mainimage/myTexture2dmaybay1",
        ]
    };
    let mut drew_tex = false;
    for name in tex_candidates {
        if let Some(img) = assets.game_texture(name) {
            let w = img.width();
            let h = img.height();
            draw_texture_ex(
                &img.texture,
                ship_x - w * 0.5,
                ship_y - h * 0.5,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(w, h)),
                    ..Default::default()
                },
            );
            drew_tex = true;
            break;
        }
    }
    if !drew_tex {
        // Fallback crisp time-machine capsule silhouette
        draw_circle(ship_x, ship_y, 24.0, Color::from_rgba(220, 232, 245, 255));
        draw_circle(ship_x + 5.0, ship_y - 4.0, 13.0, Color::from_rgba(80, 215, 255, 235));
        draw_circle_lines(ship_x, ship_y, 24.0, 2.5, Color::from_rgba(255, 184, 64, 255));
    }

    // Status caption & progress bar
    let title = if tt.sent_complete {
        if is_ring {
            "Đang hạ cánh xuyên không..."
        } else {
            "Đang hạ cánh xuống Tương lai..."
        }
    } else if is_sub {
        "Đang di chuyển bằng tàu ngầm..."
    } else if is_ring {
        "Đang kích hoạt Nhẫn thời gian..."
    } else {
        "Cỗ máy thời gian — Đang đến Tương lai..."
    };
    let font = ui.font_for_hud();
    let title_size = if state.mod_config.mobile_mode { 18 } else { 21 };
    let title_scale = ui.ui_font_scale(f32::from(title_size), true);
    let title_w = measure_text(title, font, FONT_RASTER_PX, title_scale).width;
    ui.parchment_text.set(false);
    ui.draw_txt(
        title,
        (sw - title_w) * 0.5,
        sh * 0.24,
        title_size,
        Color::from_rgba(255, 230, 128, 255),
    );

    let bar_w = (sw * 0.44).clamp(220.0, 380.0);
    let bar_h = 14.0;
    let bar_x = (sw - bar_w) * 0.5;
    let bar_y = sh * 0.64;
    let bar_rect = Rect::new(bar_x, bar_y, bar_w, bar_h);
    draw_rounded_fill(bar_rect, 7.0, Color::from_rgba(28, 36, 58, 235));
    let fill_w = (bar_w - 4.0) * tt.ship_progress.clamp(0.05, 1.0);
    draw_rounded_fill(
        Rect::new(bar_x + 2.0, bar_y + 2.0, fill_w, bar_h - 4.0),
        5.0,
        if is_ring {
            Color::from_rgba(198, 112, 255, 255)
        } else {
            Color::from_rgba(72, 224, 255, 255)
        },
    );
    draw_rectangle_lines(
        bar_x,
        bar_y,
        bar_w,
        bar_h,
        1.5,
        Color::from_rgba(255, 204, 102, 225),
    );

    if !tt.sent_complete {
        let btn_w = 152.0;
        let btn_h = 38.0;
        let btn = Rect::new((sw - btn_w) * 0.5, bar_y + 30.0, btn_w, btn_h);
        if ui.button(btn, "Đến ngay", Color::from_rgba(214, 108, 28, 255)) {
            crate::transport::speed_up_time_transport(state, net);
        }
    }
}

fn draw_fps_badge(ui: &UiController, state: &GameState, assets: &AssetStore, net: &NetworkSession) {
    // On mobile, FPS + ping are rendered cleanly under the top-left KI bar in combat HUD,
    // and hidden when full-screen panels are open.
    if state.mod_config.mobile_mode {
        return;
    }
    ui.set_camera();
    let sw = ui.view.width;
    let sh = ui.view.height;
    let height = 20.0;
    let top = if state.active_panel == ActivePanel::ModSettings {
        let menu_bottom = if state.mod_config.classic_menu {
            ui.view.panel().bottom()
        } else {
            legacy_panels::unified_menu_ui::menu_bottom(ui.view)
        };
        if sh - menu_bottom < height + 2.0 {
            return;
        }
        (sh - height - 4.0).max(menu_bottom + 2.0)
    } else if state.active_panel == ActivePanel::None {
        // Sits cleanly below the Chat & MOD buttons (which end at y = 98.0) with zero overlap!
        102.0
    } else {
        6.0
    };
    let (ping_label, ping_color) = match net.ping_ms() {
        Some(ms) if ms < 80 => (format!("{ms}ms"), Color::from_rgba(110, 255, 140, 255)),
        Some(ms) if ms < 180 => (format!("{ms}ms"), Color::from_rgba(255, 225, 95, 255)),
        Some(ms) => (format!("{ms}ms"), Color::from_rgba(255, 110, 100, 255)),
        None => ("--ms".to_owned(), Color::from_rgba(215, 200, 180, 255)),
    };
    let caption = if state.mod_config.mobile_mode {
        format!("{:.0} FPS • {ping_label}", ui.fps_value)
    } else {
        format!(
            "FPS {:.0} | {ping_label} | {}x | F9",
            ui.fps_value, assets.zoom_level
        )
    };
    let font = ui.font_for_hud();
    let fs = if state.mod_config.mobile_mode { 11.5 } else { 12.5 };
    let scale = ui.ui_font_scale(fs, true);
    let text_w = measure_text(&caption, font, FONT_RASTER_PX, scale).width;
    let badge_w = (text_w + 26.0).clamp(84.0, 236.0);
    let left = (sw - badge_w - 8.0).max(4.0);
    let badge = Rect::new(left, top, badge_w, height);
    draw_rounded_fill(badge, 5.0, Color::from_rgba(78, 44, 16, 205));
    draw_rectangle_lines(
        badge.x,
        badge.y,
        badge.w,
        badge.h,
        1.0,
        Color::from_rgba(232, 182, 92, 200),
    );
    draw_circle(left + 9.0, top + height * 0.5, 3.3, ping_color);
    let baseline = ui.font_baseline(true, scale);
    let pos = snap_to_pixel(
        vec2(left + 17.0, top + (height - fs) * 0.44 + baseline),
        ui.view.scale,
    );
    draw_text_ex(
        &caption,
        pos.x,
        pos.y,
        TextParams {
            font,
            font_size: FONT_RASTER_PX,
            font_scale: scale,
            color: Color::from_rgba(255, 244, 212, 255),
            ..Default::default()
        },
    );
}

pub(crate) fn actor_layer_camera(state: &GameState) -> Vec2 {
    vec2(
        state.camera_x,
        state.camera_y - f32::from(state.map.actor_y_offset()),
    )
}

fn render_game_screen(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    crate::character_visuals::request_bag_images(state, net);
    let viewport = viewport_pixels();
    let world = WorldView::for_platform(viewport.x, viewport.y, assets.zoom_level);
    state.camera.configure(
        world,
        vec2(
            state.map.pixel_width() as f32,
            state.map.pixel_height() as f32,
        ),
        state.player.x,
        state.player.y,
        state.player.dir,
    );
    let alpha = (state.player.motion.accumulator / crate::movement::FIXED_TIMESTEP) as f32;
    let mut camera = snap_to_pixel(state.camera.render_position(alpha), world.scale);
    if state.screen_shock > 0 {
        let index = usize::from(state.screen_shock % 4);
        camera -= vec2([1.0, -1.0, 1.0, -1.0][index], [1.0, -1.0, -1.0, 1.0][index]);
        state.screen_shock -= 1;
    }
    state.camera_x = camera.x;
    state.camera_y = camera.y;
    set_camera(&top_left_camera(world.width, world.height));
    ui.text_density.set(world.scale);

    let world_size = vec2(world.width, world.height);
    let now = crate::clock::Instant::now();
    if state.mod_config.hide_background {
        draw_rectangle(
            0.0,
            0.0,
            world.width,
            world.height,
            Color::from_rgba(18, 28, 36, 255),
        );
    } else {
        draw_game_backdrop(
            assets,
            world.width,
            world.height,
            state.map.bg_id,
            state.map.bg_type,
            state.camera_x,
            state.camera_y,
        );
        draw_world_effects(state, assets, Some(0), world_size);
        draw_bg_items_layer(state, assets, net, &[0, 4, 1], world_size);
    }
    draw_tilemap(state, assets, world.width, world.height);
    if !state.mod_config.hide_background {
        draw_world_effects(state, assets, Some(1), world_size);
        draw_bg_items_layer(state, assets, net, &[2], world_size);
    } else if state.map.always_draws_bg_items() {
        draw_bg_items_layer(state, assets, net, &[1, 2], world_size);
    }
    summon_art::draw(&mut ui.summon_art, state, world_size, now, assets.low_graphics);
    waypoint_ui::draw(ui, state, assets);
    draw_map_items(ui, state, assets, net, world_size);
    crate::transport::draw(state, assets, net, true);
    draw_npcs(ui, state, assets, net, world_size);
    magic_tree_ui::draw(ui, state, assets, net);
    crate::special_effects::draw(state, assets, net, true);
    draw_mobs(ui, state, assets, net, world_size);
    crate::transport::draw(state, assets, net, false);
    draw_remote_players(ui, state, assets, net, world_size, now);
    draw_world_effects(state, assets, Some(2), world_size);

    let capture = crate::special_effects::capture_position(
        state,
        crate::special_effects::CapturedTarget::Character(state.player.id),
    );
    if capture != Some(None) && !state.transport.hidden.contains(&state.player.id) {
        let anim_frame = if capture.is_some() {
            23
        } else if state.player.visuals.blocks_motion() || state.player.visuals.recovering.is_some()
        {
            state.player.motion.frame
        } else if state.player.status_effects.frozen() {
            23
        } else if state.player.status_effects.holding.is_some() {
            crate::status_effects::holding_frame(state, state.player.x, state.player.y)
        } else if let Some(attack) = &state.player.attack_state {
            if let Some(skill_paint) = assets.get_skill(attack.animation_paint_id) {
                attack.current_cf(skill_paint)
            } else {
                state.player.motion.frame
            }
        } else {
            if state.player.is_injure > 0 {
                23
            } else {
                state.player.motion.frame
            }
        };
        let (player_x, player_y) = state
            .player
            .motion
            .render_position(state.player.x, state.player.y);
        let (player_x, player_y) = capture
            .flatten()
            .map_or((player_x, player_y), |(x, y)| (x as f32, y as f32));
        let actor_camera = actor_layer_camera(state);
        let player = snap_to_pixel(
            vec2(
                player_x - actor_camera.x,
                player_y + f32::from(state.player.motion.fly_bob_y) - actor_camera.y,
            ),
            world.scale,
        );
        let sx = player.x;
        let sy = player.y;
        draw_character_shadow(
            assets,
            &state.map,
            player_x,
            player_y,
            actor_camera.x,
            actor_camera.y,
        );
        draw_character_extras(
            state,
            assets,
            net,
            state.player.id,
            sx,
            sy,
            state.player.dir,
            anim_frame,
            true,
        );
        let player_head = state.effective_player_head();
        let player_body = state.effective_player_body();
        let player_leg = state.effective_player_leg();
        let anim_head = if player_head == 542 {
            542 + ((state.simulation_tick / 4) % 2) as i16
        } else {
            player_head
        };
        let name_baseline_y = if state.player.dead {
            let dead_bob = if state.player.death_flight.is_none() {
                ((state.simulation_tick / 5) % 2) as f32 * 2.0
            } else {
                0.0
            };
            draw_dead_character_sprite(
                ui,
                assets,
                net,
                state.simulation_tick,
                sx,
                sy - dead_bob,
                state.player.dir,
                anim_frame,
                anim_head,
                player_body,
                &state.player.name,
                Color::from_rgba(120, 255, 140, 255),
            )
        } else if state.player.visuals.snowman()
            && draw_mob_sprite(assets, net, 110, 1, 2, state.simulation_tick,
                ((state.simulation_tick / 5) % 4) as usize, sx, sy, state.player.dir < 0).is_some()
        {
            let name_y = sy - 51.0;
            ui.actor_name(&state.player.name, sx, name_y, Color::from_rgba(120, 255, 140, 255));
            name_y
        } else {
            let run_phase = (state.player.motion.phase == crate::movement::MotionPhase::Running)
                .then_some(state.simulation_tick);
            let label_limit = radar_label_limit(state, assets, &state.player.visuals, sy);
            draw_character_sprite_animated(
                ui,
                assets,
                net,
                sx,
                sy,
                state.player.dir,
                anim_frame,
                anim_head,
                player_body,
                player_leg,
                &state.player.name,
                Color::from_rgba(120, 255, 140, 255),
                run_phase,
                label_limit,
            )
        };
        draw_character_extras(
            state,
            assets,
            net,
            state.player.id,
            sx,
            sy,
            state.player.dir,
            anim_frame,
            false,
        );
        if let Some(attack) = &state.player.attack_state {
            draw_skill_overlays(assets, net, attack, sx, sy, state.player.dir);
        }
        if state.player.flag > 0 {
            if let Some(&icon_id) = state.combat_flag_icons.get(&state.player.flag) {
                let flag_bottom_y = combat_flag_bottom_y(name_baseline_y, state.simulation_tick);
                draw_small_image_anchored(
                    assets,
                    net,
                    icon_id,
                    sx,
                    flag_bottom_y,
                    state.player.dir == 1,
                    vec2(0.5, 1.0),
                );
            }
        }
        if let Some(bubble) = &state.player.chat {
            if bubble.expires_at > now {
                draw_chat_bubble(ui, assets, sx, sy - 50.0, state.player.dir, &bubble.text);
            }
        }
    }

    crate::special_effects::draw(state, assets, net, false);
    draw_combat_projectiles(state, assets, net);
    draw_hoa_long_lien_hoan_effects(state, assets, net, world_size);
    draw_server_effects(state, assets, net);
    draw_attack_impacts(state, world_size);
    draw_van_hon_phien_soul_effects(state, world_size);
    if !state.mod_config.reduce_effects {
        draw_world_effects(state, assets, None, world_size);
        draw_world_effects(state, assets, Some(3), world_size);
        draw_ground_particles(state, assets);
    }
    draw_boss_guide_lines(ui, state, world_size);
    draw_fly_texts(ui, state, world_size);

    if !state.mod_config.hide_background {
        draw_bg_items_layer(state, assets, net, &[3], world_size);
        if !state.mod_config.reduce_effects {
            draw_world_effects(state, assets, Some(4), world_size);
        }
    }
    ui.set_camera();
    let input_enabled = ui.input_enabled.get();
    let item_confirmation_open =
        state.pending_item_confirmation.is_some() || state.pending_bag_discard.is_some();
    ui.input_enabled.set(
        input_enabled
            && state.active_panel == ActivePanel::None
            && state.typed_input.is_none()
            && !item_confirmation_open,
    );
    hud_ui::draw(ui, state, assets, net);
    ui.input_enabled
        .set(input_enabled && state.typed_input.is_none() && !item_confirmation_open);
    draw_active_panel(ui, state, assets, net, ui.view.width, ui.view.height);
    ui.input_enabled.set(input_enabled && state.typed_input.is_none());
    legacy_panels::draw_item_confirmation(ui, state, net);
    draw_bag_discard_confirmation(ui, state);
    ui.input_enabled.set(input_enabled);
    draw_typed_input_modal(ui, state, assets, net, ui.view.width, ui.view.height);
    handle_world_mouse_click(ui, state, assets, net, world);
}

fn draw_game_backdrop(
    assets: &mut AssetStore,
    sw: f32,
    sh: f32,
    bg_id: i8,
    variant: i8,
    cam_x: f32,
    cam_y: f32,
) {
    if assets.low_graphics {
        draw_rectangle(0.0, 0.0, sw, sh, Color::from_rgba(35, 86, 83, 255));
        if let Some(image) = assets.game_texture("bg/b63") {
            let y = ((cam_y as i32) >> 3) as f32 + sh * 0.5 - 50.0;
            let mut x = -(((cam_x as i32) >> 2) as f32).rem_euclid(image.width().max(1.0));
            while x < sw {
                region_low_background(&image, vec2(x, y));
                x += image.width().max(1.0);
            }
            draw_rectangle(
                0.0,
                y + image.height(),
                sw,
                (sh - y - image.height()).max(0.0),
                Color::from_rgba(77, 150, 119, 255),
            );
        }
        return;
    }
    let count = match bg_id {
        2 | 6 => 5,
        3 | 11 | 12 => 3,
        10 | 13 | 15 => 2,
        _ => 4,
    };
    let layers = assets.backdrop_layers(bg_id, variant, count);
    let sky = layers
        .iter()
        .rev()
        .flatten()
        .find(|layer| layer.top_color.a > 0.9)
        .map_or(Color::from_rgba(116, 214, 236, 255), |layer| {
            layer.top_color
        });
    draw_rectangle(0.0, 0.0, sw, sh, sky);
    let mut heights = [0.0; 5];
    for (index, layer) in layers.iter().enumerate() {
        if let Some(layer) = layer {
            heights[index] = layer.height();
        }
    }
    let offsets: [f32; 17] = [
        70.0, 120.0, 150.0, 10.0, 130.0, 40.0, 100.0, 20.0, 150.0, 100.0, -45.0, 60.0, 75.0, 75.0,
        70.0, 75.0, 75.0,
    ];
    let mut origins = [0.0; 5];
    origins[0] =
        sh * 2.0 / 3.0 - heights[0] + offsets.get(bg_id.max(0) as usize).copied().unwrap_or(70.0);
    let overlap = match bg_id {
        0 => [20.0, 30.0, 50.0, 0.0],
        1 => [40.0, heights[2] - 90.0, heights[3] - 25.0, 0.0],
        2 => [-60.0, -40.0, -10.0, 0.0],
        3 => [heights[1] + 80.0, -10.0, 0.0, 0.0],
        4 => [0.0, -20.0, heights[3] - 60.0, 0.0],
        5 => [10.0, 15.0, 50.0, 0.0],
        6 => [-30.0, 10.0, 15.0, 15.0],
        7 => [15.0, 20.0, heights[3] - 30.0, 0.0],
        8 => [-10.0, 40.0, 10.0, 0.0],
        9 => [22.0, 50.0, 0.0, 0.0],
        10 => [-10.0, 0.0, 0.0, 0.0],
        11 => [5.0, -15.0, 0.0, 0.0],
        _ => [50.0, 50.0, 90.0, 0.0],
    };
    for index in 1..count {
        origins[index] = origins[index - 1] - heights[index] + overlap[index - 1];
    }
    let x_shifts = if bg_id == 0 || bg_id == 16 {
        [1, 3, 5, 7, 8]
    } else {
        [1, 2, 3, 7, 8]
    };
    let y_shifts = match bg_id {
        1 => [1, 2, 3, 6, 8],
        2 => [1, 2, 5, 8, 10],
        4 => [1, 2, 3, 7, 8],
        5 => [2, 6, 10, 15, 15],
        _ => [2, 3, 4, 6, 10],
    };
    for index in (0..count).rev() {
        let Some(layer) = &layers[index] else {
            continue;
        };
        let width = layer.width();
        let height = layer.height();
        if width <= 0.0 || height <= 0.0 {
            continue;
        }
        let y = (origins[index] - cam_y / (1 << y_shifts[index]) as f32).round();
        if layer.bottom_color.a > 0.9 && y + height < sh {
            draw_rectangle(
                0.0,
                y + height - 1.0,
                sw,
                sh - y - height + 1.0,
                layer.bottom_color,
            );
        }
        let mut x = -(cam_x / (1 << x_shifts[index]) as f32).rem_euclid(width);
        while x < sw {
            draw_texture_ex(
                &layer.texture,
                x.round(),
                y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(width, height)),
                    ..Default::default()
                },
            );
            x += width;
        }
    }
}

fn region_low_background(image: &GameTexture, point: Vec2) {
    draw_texture_ex(
        &image.texture,
        point.x,
        point.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(image.width(), image.height())),
            ..Default::default()
        },
    );
}

fn draw_bg_items_layer(
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layers: &[i8],
    world_size: Vec2,
) {
    draw_scene_bg_items_culled(
        &state.map,
        assets,
        net,
        layers,
        vec2(state.camera_x, state.camera_y),
        Some(world_size),
    );
}

fn draw_scene_bg_items(
    map: &MapState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layers: &[i8],
    camera: Vec2,
) {
    draw_scene_bg_items_culled(map, assets, net, layers, camera, None);
}

/// Mirrors C# `BgItem.isMiniBg()`.
const fn is_mini_bg_image(image_id: i16) -> bool {
    matches!(image_id, 79 | 80 | 81 | 85 | 86 | 90 | 91 | 92 | 99..=108)
}

/// Mirrors C# `BgItem.cs:186` double-map mirror eligibility check.
pub(crate) const fn bg_item_should_mirror(image_id: i16) -> bool {
    image_id > 137
        && !matches!(
            image_id,
            156 | 157 | 159 | 165 | 167 | 168 | 169 | 170 | 238 | 241..=265
        )
}

fn draw_scene_bg_items_culled(
    map: &MapState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layers: &[i8],
    camera: Vec2,
    viewport: Option<Vec2>,
) {
    if assets.low_graphics && !map.always_draws_bg_items() {
        return;
    }
    let double_map = map.is_double_map();
    let pxw = map.pixel_width() as f32;
    let cmx = camera.x as i32;
    let cmy = camera.y as i32;

    for item in &map.bg_items {
        if !layers.contains(&item.layer) || item.image_id == 96 {
            continue;
        }
        let mut trans_x = 0_i32;
        let mut trans_y = 0_i32;
        if item.layer == 4 {
            trans_x = -cmx / 2 + 100;
        }
        if matches!(item.image_id, 28 | 67..=70) && item.layer == 3 {
            trans_x = -cmx / 3 + 200;
        }
        if is_mini_bg_image(item.image_id) && item.layer < 4 {
            trans_x = -(cmx >> 4) + 50;
            trans_y = (cmy >> 5) - 15;
        }
        let world_x = (item.x + i32::from(item.dx) + trans_x) as f32;
        let world_y = (item.y + i32::from(item.dy) + trans_y) as f32;
        let x = world_x - camera.x;
        let y = world_y - camera.y;
        let should_mirror = double_map && bg_item_should_mirror(item.image_id);
        let mirror_right_screen = pxw - world_x - camera.x;

        if let Some(view) = viewport {
            let y_out = y > view.y + 64.0 || y < -640.0;
            if y_out {
                continue;
            }
            let primary_far = x > view.x + 64.0 || x < -640.0;
            let mirror_far = !should_mirror
                || mirror_right_screen < -64.0
                || mirror_right_screen > view.x + 640.0;
            if primary_far && mirror_far {
                continue;
            }
        }
        let Some(tex) = assets.get_or_load_bg_item(item.image_id) else {
            if assets.take_missing_bg_item_request(item.image_id) {
                net.send(build_request_bg_template(item.image_id));
            }
            continue;
        };
        let w = tex.width();
        let h = tex.height();
        let y_visible = viewport.is_none_or(|view| y + h >= -32.0 && y <= view.y + 32.0);
        if !y_visible {
            continue;
        }
        let primary_visible = viewport.is_none_or(|view| x + w >= -32.0 && x <= view.x + 32.0);
        if primary_visible {
            draw_texture_ex(
                &tex.texture,
                x,
                y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(w, h)),
                    flip_x: item.trans == 2,
                    ..Default::default()
                },
            );
        }
        // Mirrors C# `BgItem.cs:186-189`: draw horizontally flipped right-half twin anchored TOP_RIGHT
        // at `pxw - (x + dx + transX)` (so left edge is `pxw - world_x - w`).
        if should_mirror {
            let mx = mirror_right_screen - w;
            let mirror_visible = viewport.is_none_or(|view| mx + w >= -32.0 && mx <= view.x + 32.0);
            if mirror_visible {
                draw_texture_ex(
                    &tex.texture,
                    mx,
                    y,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(w, h)),
                        flip_x: true,
                        ..Default::default()
                    },
                );
            }
        }
    }
}

fn draw_tilemap(state: &GameState, assets: &mut AssetStore, sw: f32, sh: f32) {
    draw_scene_tiles(
        &state.map,
        assets,
        vec2(state.camera_x, state.camera_y),
        sw,
        sh,
        state.simulation_tick,
    );
}

fn draw_scene_tiles(
    map: &MapState,
    assets: &mut AssetStore,
    camera: Vec2,
    sw: f32,
    sh: f32,
    tick: u64,
) {
    // Mirrors C# `TileMap.cs:579-582`: tile set 13 (Thần Điện 45, Tháp Karin 46, etc.) uses
    // collision-only debug tiles whose visuals come entirely from `BgItem` sprites.
    if map.tmw == 0 || map.tmh == 0 || map.tile_id == 13 {
        return;
    }
    let start_tx = ((camera.x as i32) / TILE_SIZE - 1).max(0);
    let end_tx = (((camera.x + sw) as i32) / TILE_SIZE + 2).min(map.tmw as i32);
    let start_ty = ((camera.y as i32) / TILE_SIZE - 1).max(0);
    let end_ty = (((camera.y + sh) as i32) / TILE_SIZE + 2).min(map.tmh as i32);

    for ty in start_ty..end_ty {
        for tx in start_tx..end_tx {
            let raw = map.tile_at(tx, ty);
            if raw == 0 {
                continue;
            }
            let flags = map.tile_type_at(tx, ty);
            if (flags & T_OUTSIDE) != 0 {
                continue;
            }
            let sx = (tx * TILE_SIZE) as f32 - camera.x;
            let sy = (ty * TILE_SIZE) as f32 - camera.y;
            if let Some(tex) = assets.get_or_load_tile(map.tile_id, usize::from(raw)) {
                if (flags & crate::state::T_WATERFALL) != 0 {
                    let tile_f = TILE_SIZE as f32;
                    let shift = ((tick * 2) % TILE_SIZE as u64) as f32;
                    let tw = tex.width();
                    let th = tex.height();
                    let split = shift / tile_f;
                    let top_h = th * (1.0 - split);
                    let bot_h = th * split;
                    if bot_h > 0.5 {
                        draw_texture_ex(
                            &tex,
                            sx,
                            sy,
                            WHITE,
                            DrawTextureParams {
                                source: Some(Rect::new(0.0, top_h, tw, bot_h)),
                                dest_size: Some(vec2(tile_f, shift)),
                                ..Default::default()
                            },
                        );
                    }
                    if top_h > 0.5 {
                        draw_texture_ex(
                            &tex,
                            sx,
                            sy + shift,
                            WHITE,
                            DrawTextureParams {
                                source: Some(Rect::new(0.0, 0.0, tw, top_h)),
                                dest_size: Some(vec2(tile_f, tile_f - shift)),
                                ..Default::default()
                            },
                        );
                    }
                } else {
                    draw_texture_ex(
                        &tex,
                        sx,
                        sy,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(vec2(TILE_SIZE as f32, TILE_SIZE as f32)),
                            ..Default::default()
                        },
                    );
                }
            } else {
                let fallback = if map.is_standable_pixel(tx * TILE_SIZE, ty * TILE_SIZE) {
                    Color::from_rgba(92, 145, 68, 235)
                } else {
                    Color::from_rgba(68, 92, 58, 175)
                };
                draw_rectangle(sx, sy, TILE_SIZE as f32, TILE_SIZE as f32, fallback);
            }
        }
    }
}

fn combat_flag_bottom_y(name_baseline_y: f32, simulation_tick: u64) -> f32 {
    let bob = if simulation_tick % 20 > 10 {
        ((simulation_tick % 4) / 2) as f32
    } else {
        0.0
    };
    name_baseline_y - COMBAT_FLAG_NAME_GAP + bob
}

/// Exact C# `ItemMap.paint` (`BOTTOM | HCENTER` at `y + 3`): returns `(arrow_y, label_y)`
/// directly above the dropped item's actual top edge so both the focus arrow and name
/// stay 100% centered over the item sprite regardless of icon dimensions.
fn map_item_overhead_positions(sy: f32, item_height: f32, selected: bool) -> (f32, f32) {
    let item_top = sy + MAP_ITEM_BOTTOM_OFFSET - item_height.max(12.0);
    let arrow_y = item_top - 3.0;
    let label_y = if selected {
        arrow_y - 9.0
    } else {
        item_top - 5.0
    };
    (arrow_y, label_y)
}

fn draw_map_items(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    world_size: Vec2,
) {
    let camera = actor_layer_camera(state);
    for item in &state.map.items {
        let sx = f32::from(item.x) - camera.x;
        let sy = f32::from(item.y) - camera.y;
        if sx < -80.0 || sx > world_size.x + 80.0 || sy < -80.0 || sy > world_size.y + 80.0 {
            continue;
        }
        let (name, icon_id) = state.item_templates.get(&item.template_id).map_or_else(
            || {
                (
                    std::borrow::Cow::Owned(format!("Item #{}", item.template_id)),
                    0_i16,
                )
            },
            |tpl| (std::borrow::Cow::Borrowed(tpl.name.as_str()), tpl.icon_id),
        );
        let item_bottom = sy + MAP_ITEM_BOTTOM_OFFSET;
        let item_height = if let Some(size) = draw_small_image_anchored_sized(
            assets,
            net,
            icon_id,
            sx,
            item_bottom,
            false,
            vec2(0.5, 1.0),
        ) {
            size.y
        } else {
            draw_circle(sx, sy - 5.0, 7.0, GOLD);
            15.0
        };
        let selected = state.target.item_map_id == Some(item.item_map_id);
        let (arrow_y, label_y) = map_item_overhead_positions(sy, item_height, selected);
        if selected {
            draw_focus_arrow(assets, sx, arrow_y);
        }
        ui.outlined_text(&name, sx, label_y, 7, YELLOW);
    }
}

fn draw_npcs(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    world_size: Vec2,
) {
    for npc in &state.map.npcs {
        if npc.status == 15 {
            continue;
        }
        let sx = f32::from(npc.x) - state.camera_x;
        let sy = f32::from(npc.y) - state.camera_y;
        if sx < -128.0 || sx > world_size.x + 128.0 || sy < -160.0 || sy > world_size.y + 160.0 {
            continue;
        }
        if let Some(egg) = state.mabu_egg_at(npc) {
            draw_small_image_anchored(assets, net, egg.image_id, sx, sy, false, vec2(0.5, 1.0));
            let top = sy - MABU_EGG_HEIGHT as f32;
            ui.outlined_text("Trứng Mabư", sx, top - 6.0, 8, GOLD);
            if state.target.npc_index == Some(npc.index) {
                draw_focus_arrow(assets, sx, top - 19.0);
            }
            continue;
        }
        let Some(template) = state
            .npc_templates
            .iter()
            .find(|template| template.id == npc.template_id)
        else {
            continue;
        };
        let selected = state.target.npc_index == Some(npc.index);
        let height = if matches!(template.id, 23 | 42) {
            45.0
        } else {
            32.0
        };
        match template.sprite_kind() {
            NpcSpriteKind::Hidden => continue,
            NpcSpriteKind::FixedIcon { id, bottom_offset } => {
                draw_character_shadow(
                    assets,
                    &state.map,
                    f32::from(npc.x),
                    f32::from(npc.y),
                    state.camera_x,
                    state.camera_y,
                );
                draw_small_image_anchored(
                    assets,
                    net,
                    id,
                    sx,
                    sy + f32::from(bottom_offset),
                    false,
                    vec2(0.5, 1.0),
                );
                if template.id == 6 {
                    ui.outlined_text(
                        &state.map.zone_id.to_string(),
                        sx,
                        sy - height + 19.0,
                        7,
                        WHITE,
                    );
                }
            }
            NpcSpriteKind::Character => {
                draw_character_shadow(
                    assets,
                    &state.map,
                    f32::from(npc.x),
                    f32::from(npc.y),
                    state.camera_x,
                    state.camera_y,
                );
                draw_character_sprite(
                    ui,
                    assets,
                    net,
                    sx,
                    sy,
                    1,
                    0,
                    template.head,
                    template.body,
                    template.leg,
                    "",
                    GOLD,
                );
            }
        }
        let label_gap = if template.id == 3 {
            if selected { 5.0 } else { 3.0 }
        } else if template.id == 47 {
            if selected { 47.0 } else { 40.0 }
        } else if selected {
            16.0
        } else {
            8.0
        };
        if state.map.map_id != 113 || matches!(template.id, 3 | 6) {
            ui.outlined_text(&template.name, sx, sy - height - label_gap, 6, GOLD);
        }
        if selected {
            draw_focus_arrow(assets, sx, sy - height - 9.0);
        }
    }
}

fn draw_mobs(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    world_size: Vec2,
) {
    let camera = actor_layer_camera(state);
    for (map_index, mob) in state
        .map
        .mobs
        .iter()
        .map(|mob| (Some(mob.index), mob))
        .chain(
            state
                .summoned_mobs
                .values()
                .map(|summon| (None, &summon.mob)),
        )
    {
        if mob.status == 0 {
            continue;
        }
        let capture = map_index.and_then(|index| {
            crate::special_effects::capture_position(
                state,
                crate::special_effects::CapturedTarget::Mob(index),
            )
        });
        if capture == Some(None) {
            continue;
        }
        let (x, y) = capture
            .flatten()
            .unwrap_or((i32::from(mob.x), i32::from(mob.y)));
        let sx = x as f32 - camera.x;
        let sy = y as f32 - camera.y;
        if sx < -200.0 || sx > world_size.x + 200.0 || sy < -220.0 || sy > world_size.y + 220.0 {
            continue;
        }
        let template = state
            .mob_templates
            .get(usize::from(mob.template_id))
            .filter(|t| t.id == mob.template_id)
            .or_else(|| state.mob_templates.iter().find(|t| t.id == mob.template_id));
        let name: std::borrow::Cow<'_, str> = template.map_or_else(
            || std::borrow::Cow::Owned(format!("Quái #{}", mob.template_id)),
            |t| std::borrow::Cow::Borrowed(t.name.as_str()),
        );

        let selected = map_index.is_some() && state.target.mob_index == map_index;
        let mob_type = template.map_or(0, |template| template.mob_type);
        if mob.legacy_boss.is_some() && capture.is_none() {
            if let Some(shadow) = assets.game_texture("mainImage/shadowBig") {
                let size =
                    vec2(shadow.texture.width(), shadow.texture.height()) / f32::from(shadow.zoom);
                draw_texture_ex(
                    &shadow.texture,
                    sx - size.x / 2.0,
                    f32::from(mob.y_first) - camera.y - size.y / 2.0,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(size),
                        ..Default::default()
                    },
                );
            }
        } else {
            draw_character_shadow(
                assets,
                &state.map,
                f32::from(mob.x),
                f32::from(mob.y),
                camera.x,
                camera.y,
            );
        }
        let native = mob.legacy_boss.as_ref().and_then(|boss| {
            assets
                .legacy_boss_sprite(boss.resource())
                .and_then(|sprite| draw_composite_sprite(sprite, mob.frame, sx, sy, 1.0, mob.dir < 0))
        });
        let height = native
            .or_else(|| {
                draw_mob_sprite(
                    assets,
                    net,
                    mob.template_id,
                    mob_type,
                    mob.status,
                    state.player.motion.ticks,
                    mob.frame,
                    sx,
                    sy,
                    mob.dir < 0,
                )
            })
            .map_or(32.0, |size| size.y);
        if mob.hit_flash_ticks > 0
            && state.mod_config.enhanced_combat_fx
            && !state.mod_config.reduce_effects
        {
            let flash_alpha = (f32::from(mob.hit_flash_ticks) / 5.0).clamp(0.15, 0.85);
            let cy = sy - height * 0.45;
            let r = (height * 0.46).clamp(11.0, 32.0);
            draw_circle(sx, cy, r, Color::new(1.0, 0.96, 0.82, flash_alpha * 0.52));
            draw_circle(
                sx,
                cy,
                r * 0.55,
                Color::new(1.0, 1.0, 1.0, flash_alpha * 0.72),
            );
        }
        if mob.status == 1 || mob.hp <= 0 {
            continue;
        }
        let pct = if mob.max_hp > 0 {
            (mob.hp as f32 / mob.max_hp as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if selected {
            draw_mob_health(assets, sx, sy - height - 5.0, pct);
        }
        ui.actor_name(
            &format!("{name} ({})", format_compact_vi(mob.hp)),
            sx,
            sy - height - 8.0,
            if selected { SELECTED_MOB_NAME } else { WHITE },
        );
    }
}

pub fn draw_mob_sprite(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    id: u8,
    mob_type: i8,
    status: u8,
    ticks: u64,
    frame_override: usize,
    x: f32,
    y: f32,
    flipped: bool,
) -> Option<Vec2> {
    let Some(sprite) = assets.get_or_load_mob(id) else {
        if assets.take_missing_mob_request(id) {
            net.send(build_request_mob_template(id));
        }
        return None;
    };
    let frame = if frame_override < sprite.data.frames.len() {
        frame_override
    } else {
        sprite.data.animation_frame(id, mob_type, status, ticks)
    };
    draw_composite_sprite(sprite, frame, x, y, 1.0, flipped)
}

fn draw_composite_sprite(
    sprite: &mut crate::mob::MobSprite,
    frame: usize,
    x: f32,
    y: f32,
    scale: f32,
    flipped: bool,
) -> Option<Vec2> {
    let image = sprite.texture()?;
    let zoom = f32::from(image.zoom);
    for piece in sprite.data.frames.get(frame)? {
        let Some(region) = sprite.data.region(piece.image_id) else {
            continue;
        };
        let source_x = f32::from(region.x) * zoom;
        let source_y = f32::from(region.y) * zoom;
        let width = (f32::from(region.width) * zoom).min(image.texture.width() - source_x);
        let height = (f32::from(region.height) * zoom).min(image.texture.height() - source_y);
        if width <= 0.0 || height <= 0.0 {
            continue;
        }
        let size = vec2(width / zoom, height / zoom);
        let (mut dx, dy) = piece.offset(region, flipped);
        if flipped {
            dx += f32::from(region.width) - size.x;
        }
        draw_texture_ex(
            &image.texture,
            x + dx * scale,
            y + dy * scale,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(source_x, source_y, width, height)),
                dest_size: Some(size * scale),
                flip_x: flipped,
                ..Default::default()
            },
        );
    }
    Some(vec2(sprite.data.width as f32, sprite.data.height as f32) * scale)
}

fn draw_focus_arrow(assets: &mut AssetStore, x: f32, y: f32) {
    if let Some(image) = assets.game_texture("mainImage/myTexture2dmobHP") {
        let zoom = f32::from(image.zoom);
        draw_texture_ex(
            &image.texture,
            x - 4.5,
            y - 6.0,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(0.0, 0.0, 9.0 * zoom, 6.0 * zoom)),
                dest_size: Some(vec2(9.0, 6.0)),
                ..Default::default()
            },
        );
    }
}

fn draw_mob_health(assets: &mut AssetStore, x: f32, y: f32, ratio: f32) {
    let path = if ratio < 0.3 {
        "mainImage/tm-do"
    } else if ratio < 0.6 {
        "mainImage/tm-vang"
    } else {
        "mainImage/tm-xanh"
    };
    if let Some(background) = assets.game_texture("mainImage/tm-xam") {
        draw_texture_ex(
            &background.texture,
            x - background.width() / 2.0,
            y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(background.width(), background.height())),
                ..Default::default()
            },
        );
    }
    if let Some(image) = assets.game_texture(path) {
        let width = (image.width() * ratio).floor();
        if width > 0.0 {
            let zoom = f32::from(image.zoom);
            draw_texture_ex(
                &image.texture,
                x - image.width() / 2.0,
                y,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(0.0, 0.0, width * zoom, image.texture.height())),
                    dest_size: Some(vec2(width, image.height())),
                    ..Default::default()
                },
            );
        }
    }
}

fn draw_remote_players(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    world_size: Vec2,
    now: crate::clock::Instant,
) {
    let camera = actor_layer_camera(state);
    for p in state.remote_players.values() {
        if state.transport.hidden.contains(&p.id) {
            continue;
        }
        if state.mod_config.hide_other_players
            && p.id > 0
            && state.target.player_id != Some(p.id)
            && !p.name.starts_with('$')
        {
            continue;
        }
        let capture = crate::special_effects::capture_position(
            state,
            crate::special_effects::CapturedTarget::Character(p.id),
        );
        if capture == Some(None) {
            continue;
        }
        let (x, y) = capture
            .flatten()
            .unwrap_or((i32::from(p.x), i32::from(p.y)));
        let sx = x as f32 - camera.x;
        let sy = (y + i32::from(p.movement.fly_bob_y)) as f32 - camera.y;
        if p.movement.shadow.is_none()
            && (sx < -140.0
                || sx > world_size.x + 140.0
                || sy < -180.0
                || sy > world_size.y + 180.0)
        {
            continue;
        }
        if let Some((x, y, life)) = p.movement.shadow {
            if state.simulation_tick % 2 == 0 || life > 5 {
                draw_character_sprite(
                    ui,
                    assets,
                    net,
                    f32::from(x) - camera.x,
                    f32::from(y) - camera.y,
                    p.dir,
                    if state.simulation_tick % 2 == 0 {
                        25
                    } else {
                        7
                    },
                    p.head,
                    p.body,
                    p.leg,
                    "",
                    WHITE,
                );
            }
        }
        draw_character_shadow(
            assets,
            &state.map,
            f32::from(p.x),
            f32::from(p.y),
            camera.x,
            camera.y,
        );
        let (display_name, is_pet_name) = if let Some(stripped) = p.name.strip_prefix('$') {
            (stripped, true)
        } else if let Some(stripped) = p.name.strip_prefix('#') {
            (stripped, true)
        } else {
            (p.name.as_str(), false)
        };
        let same_clan = state.player.clan_id > 0 && p.clan_id == state.player.clan_id;
        let color = if is_pet_name {
            Color::from_rgba(120, 215, 255, 255)
        } else if matches!(p.pk_type, 3 | 5) {
            Color::from_rgba(255, 65, 55, 255)
        } else if p.pk_type == 4 {
            YELLOW
        } else if same_clan {
            Color::from_rgba(92, 230, 92, 255)
        } else {
            WHITE
        };
        let cf = if capture.is_some() {
            23
        } else if p.visuals.blocks_motion() || p.visuals.recovering.is_some() {
            p.cf
        } else if p.status_effects.frozen() {
            23
        } else if p.status_effects.holding.is_some() {
            crate::status_effects::holding_frame(state, p.x, p.y)
        } else if let Some(attack) = &p.attack_state {
            if let Some(skill_paint) = assets.get_skill(attack.animation_paint_id) {
                attack.current_cf(skill_paint)
            } else {
                p.cf
            }
        } else {
            if p.is_injure > 0 { 23 } else { p.cf }
        };
        let anim_head = if p.head == 542 {
            542 + ((state.simulation_tick / 4) % 2) as i16
        } else {
            p.head
        };
        draw_character_extras(state, assets, net, p.id, sx, sy, p.dir, cf, true);
        let name_baseline_y = if p.dead {
            let dead_bob = if p.death_flight.is_none() {
                ((state.simulation_tick / 5) % 2) as f32 * 2.0
            } else {
                0.0
            };
            draw_dead_character_sprite(
                ui,
                assets,
                net,
                state.simulation_tick,
                sx,
                sy - dead_bob,
                p.dir,
                cf,
                anim_head,
                p.body,
                display_name,
                color,
            )
        } else if p.visuals.snowman()
            && draw_mob_sprite(assets, net, 110, 1, 2, state.simulation_tick,
                ((state.simulation_tick / 5) % 4) as usize, sx, sy, p.dir < 0).is_some()
        {
            let name_y = sy - 51.0;
            ui.actor_name(display_name, sx, name_y, color);
            name_y
        } else {
            let run_phase = (p.status_me == 2).then_some(state.simulation_tick);
            let label_limit = radar_label_limit(state, assets, &p.visuals, sy);
            draw_character_sprite_animated(
                ui,
                assets,
                net,
                sx,
                sy,
                p.dir,
                cf,
                anim_head,
                p.body,
                p.leg,
                display_name,
                color,
                run_phase,
                label_limit,
            )
        };
        draw_character_extras(state, assets, net, p.id, sx, sy, p.dir, cf, false);
        if p.hit_flash_ticks > 0
            && !p.dead
            && state.mod_config.enhanced_combat_fx
            && !state.mod_config.reduce_effects
        {
            let flash_alpha = (f32::from(p.hit_flash_ticks) / 4.0).clamp(0.18, 0.85);
            draw_circle(
                sx,
                sy - 20.0,
                16.0,
                Color::new(1.0, 0.94, 0.78, flash_alpha * 0.48),
            );
            draw_circle(
                sx,
                sy - 20.0,
                8.5,
                Color::new(1.0, 1.0, 1.0, flash_alpha * 0.68),
            );
        }
        if let Some(attack) = &p.attack_state {
            draw_skill_overlays(assets, net, attack, sx, sy, p.dir);
        }
        if p.flag > 0 {
            if let Some(&icon_id) = state.combat_flag_icons.get(&p.flag) {
                let flag_bottom_y = combat_flag_bottom_y(name_baseline_y, state.simulation_tick);
                draw_small_image_anchored(
                    assets,
                    net,
                    icon_id,
                    sx,
                    flag_bottom_y,
                    p.dir == 1,
                    vec2(0.5, 1.0),
                );
            }
        }
        if state.target.player_id == Some(p.id) {
            let pct = if p.max_hp > 0 {
                (p.hp as f32 / p.max_hp as f32).clamp(0.0, 1.0)
            } else {
                1.0
            };
            draw_mob_health(assets, sx, sy - 50.0, pct);
            draw_focus_arrow(assets, sx, sy - 58.0);
        }
        if let Some(bubble) = &p.chat {
            if bubble.expires_at > now {
                draw_chat_bubble(ui, assets, sx, sy - 50.0, p.dir, &bubble.text);
            }
        }
    }
}

fn draw_character_shadow(
    assets: &mut AssetStore,
    map: &MapState,
    x: f32,
    y: f32,
    camera_x: f32,
    camera_y: f32,
) {
    let Some(ground) = map.find_ground_y(x as i32, y as i32) else {
        return;
    };
    if ground - y as i32 > 30 * TILE_SIZE {
        return;
    }
    if let Some(shadow) = assets.game_texture("mainImage/myTexture2dbong") {
        draw_texture_ex(
            &shadow.texture,
            x - camera_x - shadow.width() / 2.0,
            ground as f32 - camera_y - shadow.height() / 2.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(shadow.width(), shadow.height())),
                ..Default::default()
            },
        );
    }
}

/// Exact port of C# `Char.paintCharWithoutSkill` when `statusMe == 14` (`Char.cs:6238-6264`):
/// Draws twinkling `myTexture2dflare`, spirit/ghost body (`SmallImage 834`), golden angel halo (`SmallImage 79`),
/// and character head on top.
#[allow(clippy::too_many_arguments)]
fn draw_dead_character_sprite(
    ui: &UiController,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    tick: u64,
    sx: f32,
    sy: f32,
    dir: i8,
    cf: usize,
    head_part: i16,
    body_part: i16,
    label: &str,
    label_color: Color,
) -> f32 {
    let frame = CHAR_INFO[cf.min(CHAR_INFO.len() - 1)];
    let flip = dir < 0;
    let dir_sign = if dir >= 0 { 1.0 } else { -1.0 };

    let head_pi = assets
        .parts
        .get(usize::try_from(head_part).unwrap_or(usize::MAX))
        .and_then(|part| {
            let idx = usize::try_from(frame[0][0].max(0)).unwrap_or(0);
            part.images.get(idx)
        })
        .copied();
    let body_pi = assets
        .parts
        .get(usize::try_from(body_part).unwrap_or(usize::MAX))
        .and_then(|part| {
            let idx = usize::try_from(frame[2][0].max(0)).unwrap_or(0);
            part.images.get(idx)
        })
        .copied();

    // C# `ch = CharInfo[0][0][2] + ph.pi[CharInfo[0][0][0]].dy + 10` (typically ~34..42)
    let ch = assets
        .parts
        .get(usize::try_from(head_part).unwrap_or(usize::MAX))
        .and_then(|part| {
            let idx = usize::try_from(CHAR_INFO[0][0][0].max(0)).unwrap_or(0);
            part.images.get(idx)
        })
        .map_or(36.0, |pi| {
            f32::from(CHAR_INFO[0][0][2] + i16::from(pi.dy) + 10)
        })
        .max(30.0);

    // 1. Twinkling flare above the halo (3 out of 4 ticks, exact `Char.cs:6240-6243`)
    if tick % 4 > 0 {
        if let Some(flare) = assets.game_texture("mainImage/myTexture2dflare") {
            let w = flare.width();
            let h = flare.height();
            draw_texture_ex(
                &flare.texture,
                sx - w * 0.5,
                sy - ch - 11.0 - h * 0.5,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(w, h)),
                    ..Default::default()
                },
            );
        }
    }

    // 2. Floating spirit/ghost body (`SmallImage 834`, TOP_CENTER anchor, exact `Char.cs:6244-6249`)
    let extra_head_y = if matches!(head_part, 89 | 457 | 460..=466) {
        15.0
    } else {
        0.0
    };
    let body_top_y = sy - f32::from(frame[2][2]) + body_pi.map_or(0.0, |pi| f32::from(pi.dy)) - 2.0
        + extra_head_y;
    if let Some(spirit) = assets.get_or_load_small_image(834) {
        draw_texture_ex(
            &spirit.texture,
            sx - spirit.width * 0.5,
            body_top_y,
            WHITE,
            DrawTextureParams {
                source: Some(spirit.source),
                dest_size: Some(vec2(spirit.width, spirit.height)),
                flip_x: flip,
                ..Default::default()
            },
        );
    } else if assets.take_missing_icon_request(834) {
        net.send(build_request_icon(834));
    }

    // 3. Golden angel halo (`SmallImage 79`, HCENTER | BOTTOM anchor, exact `Char.cs:6250`)
    if let Some(halo) = assets.get_or_load_small_image(79) {
        draw_texture_ex(
            &halo.texture,
            sx - halo.width * 0.5,
            sy - ch - 8.0 - halo.height,
            WHITE,
            DrawTextureParams {
                source: Some(halo.source),
                dest_size: Some(vec2(halo.width, halo.height)),
                ..Default::default()
            },
        );
    } else if assets.take_missing_icon_request(79) {
        net.send(build_request_icon(79));
    }

    // 4. Character head on top of the spirit body (exact `Char.cs:6251-6261`)
    if let Some(pi) = head_pi {
        let dx = f32::from(frame[0][1] + i16::from(pi.dx)) * dir_sign;
        let dy = f32::from(-frame[0][2] + i16::from(pi.dy));
        draw_small_image(assets, net, pi.id, sx + dx, sy + dy, flip);
    }

    let name_y = sy - ch - 34.0;
    if !label.is_empty() {
        ui.actor_name(label, sx, name_y, label_color);
    }
    name_y
}

/// Transparent 1x1 dummy placeholder icon used by full-body costumes to hide separate head/leg slots.
pub(crate) const INVISIBLE_PLACEHOLDER_ICON_ID: i16 = 2955;

#[inline]
pub(crate) fn is_skipped_part_icon(id: i16) -> bool {
    id <= 0 || id == INVISIBLE_PLACEHOLDER_ICON_ID
}

pub(crate) fn character_label_anchor_y(
    assets: &AssetStore,
    cf: usize,
    sy: f32,
    head_part: i16,
    body_part: i16,
) -> f32 {
    let frame = CHAR_INFO[cf.min(CHAR_INFO.len() - 1)];
    let head_pose = frame[0];
    if let Some(head) = assets
        .parts
        .get(usize::try_from(head_part).unwrap_or(usize::MAX))
        .and_then(|part| part.images.get(head_pose[0].max(0) as usize))
        .filter(|pi| !is_skipped_part_icon(pi.id))
    {
        return sy + f32::from(i16::from(head.dy) - head_pose[2]);
    }
    let body_pose = frame[2];
    if let Some(body) = assets
        .parts
        .get(usize::try_from(body_part).unwrap_or(usize::MAX))
        .and_then(|part| part.images.get(body_pose[0].max(0) as usize))
        .filter(|pi| !is_skipped_part_icon(pi.id))
    {
        return sy + f32::from(i16::from(body.dy) - body_pose[2]);
    }
    sy - 39.0
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FullbodyPoseOverride {
    pub icon_id: i16,
    pub rel_x: i16,
    pub rel_y: i16,
}

pub(crate) const FLEURDELYS_EXTRA_ICONS: [i16; 1] = [17813];
pub(crate) const MAKIMA_EXTRA_ICONS: [i16; 1] = [17817];
pub(crate) const DARKSAIYAN_EXTRA_ICONS: [i16; 1] = [17823];
pub(crate) const GOKUSSJ5_EXTRA_ICONS: [i16; 1] = [17831];
pub(crate) const SSJ100_EXTRA_ICONS: [i16; 1] = [17851];
pub(crate) const WANGLIN_EXTRA_ICONS: [i16; 1] = [17871];
pub(crate) const LYMOUYEN_EXTRA_ICONS: [i16; 1] = [17904];
pub(crate) const GOKURAINBOW_EXTRA_ICONS: [i16; 1] = [17924];
pub(crate) const LUFFYGEAR4_EXTRA_ICONS: [i16; 1] = [17944];

pub(crate) fn extended_costume_extra_icons(
    head_part: i16,
    body_part: i16,
    leg_part: i16,
) -> Option<&'static [i16]> {
    match (head_part, body_part, leg_part) {
        (2334, 2335, 2336) => Some(&FLEURDELYS_EXTRA_ICONS),
        (2331, 2332, 2333) => Some(&MAKIMA_EXTRA_ICONS),
        (2328, 2329, 2330) => Some(&DARKSAIYAN_EXTRA_ICONS),
        (2317, 2318, 2319) => Some(&GOKUSSJ5_EXTRA_ICONS),
        (2337, 2338, 2339) => Some(&SSJ100_EXTRA_ICONS),
        (2340, 2341, 2342) => Some(&WANGLIN_EXTRA_ICONS),
        (2343, 2344, 2345) => Some(&LYMOUYEN_EXTRA_ICONS),
        (2346, 2347, 2348) => Some(&GOKURAINBOW_EXTRA_ICONS),
        (2349, 2350, 2351) => Some(&LUFFYGEAR4_EXTRA_ICONS),
        _ => None,
    }
}

#[path = "noel_costume_frames.rs"]
mod noel_costume_frames;

/// Noel costumes have a dedicated full-body sprite for each pose.
/// Other full-body costumes only override horizontal flight on CF 8.
/// Ground running (`CF 2..6`) uses each costume's native 5-frame upright grounded NRO run cycle
/// directly from `Part` `Body[2..6]` (matching `#1697 CT Gogeta`, `#1754 Broly`, `#1567 Frieren`).
pub(crate) fn extended_fullbody_pose_override(
    head_part: i16,
    body_part: i16,
    leg_part: i16,
    cf: usize,
    _run_phase: Option<u64>,
) -> Option<FullbodyPoseOverride> {
    if (2361..=2379).contains(&head_part)
        && (head_part - 2361) % 3 == 0
        && body_part == head_part + 1
        && leg_part == head_part + 2
    {
        let index = (head_part - 2361) / 3;
        let &(rel_x, rel_y) = noel_costume_frames::OFFSETS[index as usize].get(cf)?;
        return Some(FullbodyPoseOverride {
            icon_id: 31741 + index * 34 + cf as i16,
            rel_x,
            rel_y,
        });
    }
    if cf != 8 {
        return None;
    }
    match (head_part, body_part, leg_part) {
        (2334, 2335, 2336) => Some(FullbodyPoseOverride {
            icon_id: 17813,
            rel_x: -24,
            rel_y: -53,
        }),
        (2331, 2332, 2333) => Some(FullbodyPoseOverride {
            icon_id: 17817,
            rel_x: -24,
            rel_y: -53,
        }),
        (2328, 2329, 2330) => Some(FullbodyPoseOverride {
            icon_id: 17823,
            rel_x: -25,
            rel_y: -54,
        }),
        (2317, 2318, 2319) => Some(FullbodyPoseOverride {
            icon_id: 17831,
            rel_x: -29,
            rel_y: -50,
        }),
        (2337, 2338, 2339) => Some(FullbodyPoseOverride {
            icon_id: 17851,
            rel_x: -24,
            rel_y: -52,
        }),
        (2340, 2341, 2342) => Some(FullbodyPoseOverride {
            icon_id: 17871,
            rel_x: -31,
            rel_y: -52,
        }),
        (2343, 2344, 2345) => Some(FullbodyPoseOverride {
            icon_id: 17904,
            rel_x: -32,
            rel_y: -52,
        }),
        (2346, 2347, 2348) => Some(FullbodyPoseOverride {
            icon_id: 17924,
            rel_x: -20,
            rel_y: -52,
        }),
        (2349, 2350, 2351) => Some(FullbodyPoseOverride {
            icon_id: 17944,
            rel_x: -18,
            rel_y: -52,
        }),
        _ => None,
    }
}

pub fn draw_character_sprite(
    ui: &UiController,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    sx: f32,
    sy: f32,
    dir: i8,
    cf: usize,
    head_part: i16,
    body_part: i16,
    leg_part: i16,
    label: &str,
    label_color: Color,
) {
    let _ = draw_character_sprite_animated(
        ui,
        assets,
        net,
        sx,
        sy,
        dir,
        cf,
        head_part,
        body_part,
        leg_part,
        label,
        label_color,
        None,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_character_sprite_animated(
    ui: &UiController,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    sx: f32,
    sy: f32,
    dir: i8,
    cf: usize,
    head_part: i16,
    body_part: i16,
    leg_part: i16,
    label: &str,
    label_color: Color,
    run_phase: Option<u64>,
    label_limit: Option<f32>,
) -> f32 {
    draw_character_sprite_scaled_animated(
        assets, net, sx, sy, 1.0, dir, cf, head_part, body_part, leg_part, run_phase,
    );
    let head_y = extended_fullbody_pose_override(head_part, body_part, leg_part, cf, run_phase)
        .map_or_else(
            || character_label_anchor_y(assets, cf, sy, head_part, body_part),
            |ov| sy + f32::from(ov.rel_y),
        );
    let name_y = (head_y - ACTOR_NAME_HEAD_GAP).min(label_limit.unwrap_or(f32::INFINITY));
    if !label.is_empty() {
        ui.actor_name(label, sx, name_y, label_color);
    }
    name_y
}

/// Returns `(min_x, max_x, min_y, max_y)` in logical `scale = 1.0` pixels relative to `(sx, sy)`
/// for idle pose `cf = 0` (`dir = 1`) of `(head_part, body_part, leg_part)`.
/// Ignores tiny placeholder sprites (e.g. 1x1 invisible dummy parts used by full-body costumes).
pub(crate) fn character_sprite_logical_bounds(
    assets: &mut AssetStore,
    head_part: i16,
    body_part: i16,
    leg_part: i16,
) -> Option<(f32, f32, f32, f32)> {
    let frame = CHAR_INFO[0];
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for (part_slot, part_id) in [(0_usize, head_part), (1, leg_part), (2, body_part)] {
        let pi_idx = usize::try_from(frame[part_slot][0].max(0)).unwrap_or(0);
        let Some(pi) = assets
            .parts
            .get(usize::try_from(part_id).unwrap_or(usize::MAX))
            .and_then(|part| part.images.get(pi_idx))
            .copied()
        else {
            continue;
        };
        if is_skipped_part_icon(pi.id) {
            continue;
        }
        let Some(image) = assets.get_or_load_small_image(pi.id) else {
            continue;
        };
        if image.width <= 4.0 && image.height <= 4.0 {
            continue;
        }
        let x0 = f32::from(frame[part_slot][1] + i16::from(pi.dx));
        let y0 = f32::from(-frame[part_slot][2] + i16::from(pi.dy));
        min_x = min_x.min(x0);
        max_x = max_x.max(x0 + image.width);
        min_y = min_y.min(y0);
        max_y = max_y.max(y0 + image.height);
    }

    if min_x.is_finite() && max_x > min_x && max_y > min_y {
        Some((min_x, max_x, min_y, max_y))
    } else {
        None
    }
}

/// Renders a crisp scaled character paperdoll (head, body, leg) for the centered UI showcase.
pub(crate) fn draw_character_sprite_scaled(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    sx: f32,
    sy: f32,
    scale: f32,
    dir: i8,
    cf: usize,
    head_part: i16,
    body_part: i16,
    leg_part: i16,
) {
    draw_character_sprite_scaled_animated(
        assets, net, sx, sy, scale, dir, cf, head_part, body_part, leg_part, None,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_character_sprite_scaled_animated(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    sx: f32,
    sy: f32,
    scale: f32,
    dir: i8,
    cf: usize,
    head_part: i16,
    body_part: i16,
    leg_part: i16,
    run_phase: Option<u64>,
) {
    let flip = dir < 0;
    let dir_sign = if dir >= 0 { 1.0 } else { -1.0 };

    if let Some(ov) = extended_fullbody_pose_override(head_part, body_part, leg_part, cf, run_phase) {
        if let Some(extra_icons) = extended_costume_extra_icons(head_part, body_part, leg_part) {
            for &extra_id in extra_icons {
                if assets.get_or_load_small_image(extra_id).is_none()
                    && assets.take_missing_icon_request(i32::from(extra_id))
                {
                    net.send(build_request_icon(i32::from(extra_id)));
                }
            }
        }
        if let Some(image) = assets.get_or_load_small_image(ov.icon_id) {
            let w = (image.width * scale).round();
            let h = (image.height * scale).round();
            let dx = f32::from(ov.rel_x) * dir_sign * scale;
            let dy = f32::from(ov.rel_y) * scale;
            let draw_x = (if flip { sx + dx - w } else { sx + dx }).round();
            let draw_y = (sy + dy).round();
            draw_texture_ex(
                &image.texture,
                draw_x,
                draw_y,
                WHITE,
                DrawTextureParams {
                    source: Some(image.source),
                    dest_size: Some(vec2(w, h)),
                    flip_x: flip,
                    ..Default::default()
                },
            );
            return;
        } else if assets.take_missing_icon_request(i32::from(ov.icon_id)) {
            net.send(build_request_icon(i32::from(ov.icon_id)));
        }
    }

    let frame = CHAR_INFO[cf.min(CHAR_INFO.len() - 1)];

    for (part_slot, part_id) in [(0_usize, head_part), (1, leg_part), (2, body_part)] {
        let pi_idx = usize::try_from(frame[part_slot][0].max(0)).unwrap_or(0);
        let Some(pi) = assets
            .parts
            .get(usize::try_from(part_id).unwrap_or(usize::MAX))
            .and_then(|part| part.images.get(pi_idx))
            .copied()
        else {
            continue;
        };
        if is_skipped_part_icon(pi.id) {
            continue;
        }
        let dx = f32::from(frame[part_slot][1] + i16::from(pi.dx)) * dir_sign * scale;
        let dy = f32::from(-frame[part_slot][2] + i16::from(pi.dy)) * scale;
        if let Some(image) = assets.get_or_load_small_image(pi.id) {
            let w = (image.width * scale).round();
            let h = (image.height * scale).round();
            let draw_x = (if flip { sx + dx - w } else { sx + dx }).round();
            let draw_y = (sy + dy).round();
            // SSJ5 uses one long-hair sprite for both running and combat.
            // Tilt its running poses around the collar so it stays attached to the torso.
            let (rotation, pivot) = if part_slot == 0
                && (head_part, body_part, leg_part) == (2317, 2318, 2319)
                && matches!(pi.id, 17667 | 31727)
                && (3..=6).contains(&cf)
            {
                let tilt = [8.0_f32, 2.0, 6.0, -2.0][cf - 3];
                let neck_x = if flip { 0.4875 } else { 0.5125 };
                (
                    tilt.to_radians() * dir_sign,
                    Some(vec2(draw_x + w * neck_x, draw_y + h * (110.0 / 168.0))),
                )
            } else {
                (0.0, None)
            };
            draw_texture_ex(
                &image.texture,
                draw_x,
                draw_y,
                WHITE,
                DrawTextureParams {
                    source: Some(image.source),
                    dest_size: Some(vec2(w, h)),
                    flip_x: flip,
                    rotation,
                    pivot,
                    ..Default::default()
                },
            );
        } else if assets.take_missing_icon_request(i32::from(pi.id)) {
            net.send(build_request_icon(i32::from(pi.id)));
        }
    }
}

pub(crate) fn draw_frame_image_scaled(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    name: &str,
    frame: usize,
    x: f32,
    y: f32,
    scale: f32,
    flip: bool,
    bottom: bool,
) -> bool {
    let image = assets.frame_image(name).and_then(|image| {
        let width = image.width as f32;
        let height = image.frame_height as f32;
        let frame = frame % image.frames;
        Some((image.texture()?, width, height, frame))
    });
    let Some((image, width, height, frame)) = image else {
        assets.request_frame_image(name, net);
        return false;
    };
    let zoom = f32::from(image.zoom);
    let size = vec2(
        (width / zoom * scale).round(),
        (height / zoom * scale).round(),
    );
    draw_texture_ex(
        &image.texture,
        (x - size.x * 0.5).round(),
        (y - if bottom { size.y } else { size.y * 0.5 }).round(),
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(0.0, height * frame as f32, width, height)),
            dest_size: Some(size),
            flip_x: flip,
            ..Default::default()
        },
    );
    true
}

pub(crate) fn draw_frame_image(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    name: &str,
    frame: usize,
    x: f32,
    y: f32,
    flip: bool,
    bottom: bool,
) -> bool {
    let image = assets.frame_image(name).and_then(|image| {
        let width = image.width as f32;
        let height = image.frame_height as f32;
        let frame = frame % image.frames;
        Some((image.texture()?, width, height, frame))
    });
    let Some((image, width, height, frame)) = image else {
        assets.request_frame_image(name, net);
        return false;
    };
    let zoom = f32::from(image.zoom);
    let size = vec2(width / zoom, height / zoom);
    draw_texture_ex(
        &image.texture,
        x - size.x / 2.0,
        y - if bottom { size.y } else { size.y / 2.0 },
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(0.0, height * frame as f32, width, height)),
            dest_size: Some(size),
            flip_x: flip,
            ..Default::default()
        },
    );
    true
}

fn fit_showcase_bag_size(
    raw_w: f32,
    raw_h: f32,
    scale: f32,
    max_w: f32,
    max_h: f32,
) -> (f32, f32) {
    let mut draw_w = raw_w * scale;
    let mut draw_h = raw_h * scale;
    if draw_w > max_w || draw_h > max_h {
        let ratio = (max_w / draw_w.max(1.0)).min(max_h / draw_h.max(1.0));
        draw_w *= ratio;
        draw_h *= ratio;
    }
    (draw_w, draw_h)
}

fn draw_bag_accessory_preview(
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    x: f32,
    y: f32,
    scale: f32,
    bounds: Rect,
) {
    let bag = state.effective_player_bag();
    if let Some(frames) = state.clan.clan_images.get(&bag).filter(|frames| !frames.is_empty()) {
        let icon = frames[(state.simulation_tick as usize / 4) % frames.len()];
        if let Some(image) = assets.get_or_load_small_image(icon) {
            let max_w = (bounds.w * 0.96).max(96.0);
            let max_h = (bounds.h * 0.92).max(110.0);
            let bag_scale = scale * 1.15;
            let (draw_w, draw_h) =
                fit_showcase_bag_size(image.width, image.height, bag_scale, max_w, max_h);
            let draw_x = (x - 12.0 * scale - draw_w * 0.5)
                .clamp(bounds.x + 2.0, (bounds.right() - draw_w - 2.0).max(bounds.x + 2.0));
            let draw_y = (y - 24.0 * scale - draw_h * 0.5)
                .clamp(bounds.y + 2.0, (bounds.bottom() - draw_h - 2.0).max(bounds.y + 2.0));
            draw_texture_ex(
                &image.texture,
                draw_x,
                draw_y,
                WHITE,
                DrawTextureParams {
                    source: Some(image.source),
                    dest_size: Some(vec2(draw_w, draw_h)),
                    ..Default::default()
                },
            );
        } else if icon > 0 {
            let id_i32 = i32::from(icon);
            if assets.take_missing_icon_request(id_i32) {
                net.send(build_request_icon(id_i32));
            }
        }
        return;
    }
    let Some(effect) = state.world_effects.iter().find(|effect| {
        effect.bag_accessory
            && effect.character == Some(state.player.id)
            && effect.id == i16::from(bag)
    }) else {
        return;
    };
    if let Some(sprite) = assets.get_world_effect(effect.id) {
        let offset_y = if state.player.visuals.monkey == 0 { 25.0 } else { 35.0 };
        let eff_scale = scale * 1.15;
        draw_composite_sprite(
            sprite,
            effect.frame,
            x - 16.0 * scale,
            y - offset_y * eff_scale,
            eff_scale,
            false,
        );
    }
}

// Aura 0 and 1 are used by the collection. Aura 1 has a transparent 1x1 front.
fn world_back_aura(local: bool, aura: i16) -> bool {
    !local || matches!(aura, 0 | 1 | 95 | 96)
}

fn radar_label_limit(
    state: &GameState,
    assets: &AssetStore,
    visuals: &crate::character_visuals::CharacterVisuals,
    sy: f32,
) -> Option<f32> {
    if state.active_panel != ActivePanel::None || !visuals.aura_visible() {
        return None;
    }
    let key = match visuals.aura {
        0 => "aura_0_0",
        1 => "aura_1_0",
        _ => return None,
    };
    // The rear layer has already been drawn. Use its actual frame size at any zoom.
    let image = assets.frame_images.get(key)?;
    let height = image.frame_height as f32 / f32::from(image.zoom);
    Some((sy + 2.0 - height - 5.0).max(12.0))
}

#[allow(clippy::too_many_arguments)]
fn draw_character_extras(
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    id: i32,
    sx: f32,
    sy: f32,
    dir: i8,
    frame: usize,
    behind: bool,
) {
    crate::mounts::draw(state, assets, net, id, behind);
    let local = id == state.player.id;
    if local && behind && !state.player.dead && !state.mod_config.reduce_effects {
        legacy_panels::unified_menu_ui::draw_equipped_activation_glow(
            &state.player.equipment,
            vec2(sx, sy),
            1.0,
            state.simulation_tick,
            true,
        );
    }
    let visuals = if local {
        &state.player.visuals
    } else {
        &state.remote_players[&id].visuals
    };
    let tick = state.simulation_tick;
    // When `behind == true`, draw aura and set effects FIRST so back accessories
    // (đeo lưng: flag_bag icons + bag_accessory sprites like Nhân Hoàng Cờ) layer ON TOP of aura.
    if behind {
        if visuals.aura_visible()
            && state.active_panel == ActivePanel::None
            && world_back_aura(local, visuals.aura)
        {
            let world_aura_scale = if visuals.aura == 95 { 1.22 } else { 1.0 };
            draw_frame_image_scaled(
                assets,
                net,
                &format!("aura_{}_0", visuals.aura),
                (tick / 4) as usize,
                sx,
                sy + 2.0,
                world_aura_scale,
                dir != 1,
                true,
            );
        }
        if visuals.set_effect >= 0 {
            draw_frame_image(
                assets,
                net,
                &format!("set_eff_{}_0", visuals.set_effect),
                (tick / 4) as usize,
                sx,
                sy + 3.0,
                dir != 1,
                true,
            );
        }
        let bag = if local {
            state.effective_player_bag()
        } else {
            state.remote_players[&id].bag
        };
        if let Some(frames) = state.clan.clan_images.get(&bag).filter(|frames| !frames.is_empty()) {
            let icon = frames[(tick as usize / 4) % frames.len()];
            draw_small_image_anchored(
                assets,
                net,
                icon,
                sx - 8.0 * f32::from(dir),
                sy - 18.0,
                dir != 1,
                vec2(0.5, 0.5),
            );
        }
    }
    if visuals.hat >= 0 {
        const HAT_INFO: [(i16, i16); 32] = [
            (5, -7),
            (5, -7),
            (5, -8),
            (5, -7),
            (5, -6),
            (5, -8),
            (5, -7),
            (9, 0),
            (11, 1),
            (4, 0),
            (4, -1),
            (4, 8),
            (6, 5),
            (6, -6),
            (2, -5),
            (7, -8),
            (7, -6),
            (8, 0),
            (7, 5),
            (9, -7),
            (7, -3),
            (2, 8),
            (4, 5),
            (10, -5),
            (9, -5),
            (9, -5),
            (6, -6),
            (2, -5),
            (7, -8),
            (7, -6),
            (9, -7),
            (7, -3),
        ];
        if let Some(&(dx, dy)) = HAT_INFO.get(frame) {
            let body = if local {
                state.effective_player_body()
            } else {
                state.remote_players[&id].body
            };
            let info = CHAR_INFO[frame][2];
            let offset_y = assets
                .parts
                .get(body as usize)
                .and_then(|part| part.images.get(info[0] as usize))
                .map_or(0, |part| i16::from(part.dy));
            let horizontal = matches!(frame,2..=6 | 9 | 10 | 13..=16 | 26..=29);
            let name = format!(
                "hat_{}_{}{}",
                if behind { "sau" } else { "truoc" },
                if horizontal { "ngang_" } else { "" },
                visuals.hat
            );
            draw_frame_image(
                assets,
                net,
                &name,
                (tick / 4) as usize,
                sx + f32::from(dx) * f32::from(dir),
                sy + f32::from(-info[2] + offset_y + dy),
                dir != 1,
                true,
            );
        }
    }
    for effect in state.world_effects.iter().filter(|effect| {
        effect.attached
            && effect.character == Some(id)
            && ((effect.bag_accessory && behind)
                || (!effect.bag_accessory && effect.layer == Some(i8::from(!behind))))
    }) {
        let stationary = if local {
            matches!(
                state.player.motion.phase,
                crate::movement::MotionPhase::Standing | crate::movement::MotionPhase::Flying
            )
        } else {
            matches!(state.remote_players[&id].status_me, 1 | 6)
        };
        if effect.stand_only && !stationary {
            continue;
        }
        if let Some(sprite) = assets.get_world_effect(effect.id) {
            let (mut x, mut y) = (sx, sy);
            if effect.status_driven {
                x -= f32::from(dir) * 15.0;
                y -= if visuals.monkey == 0 { 25.0 } else { 35.0 };
            }
            draw_composite_sprite(
                sprite,
                effect.frame,
                x,
                y - if effect.actor_space {
                    0.0
                } else {
                    f32::from(state.map.actor_y_offset())
                },
                1.0,
                effect.status_driven && dir != 1,
            );
        }
    }
    if !behind {
        if visuals.aura_visible()
            && state.active_panel == ActivePanel::None
            && !assets.low_graphics
        {
            let world_aura_scale = if visuals.aura == 95 { 1.22 } else { 1.0 };
            draw_frame_image_scaled(
                assets,
                net,
                &format!("aura_{}_1", visuals.aura),
                (tick / 4) as usize,
                sx,
                sy + 2.0,
                world_aura_scale,
                dir != 1,
                true,
            );
        }
        if visuals.set_effect >= 0 {
            draw_frame_image(
                assets,
                net,
                &format!("set_eff_{}_1", visuals.set_effect),
                (tick / 4) as usize,
                sx,
                sy + 8.0,
                dir != 1,
                true,
            );
        }
        if local && !state.player.dead && !state.mod_config.reduce_effects {
            legacy_panels::unified_menu_ui::draw_equipped_activation_glow(
                &state.player.equipment,
                vec2(sx, sy),
                1.0,
                state.simulation_tick,
                false,
            );
        }
    }
    if !behind {
        if let Some(pet) = &visuals.follower {
            let image = assets.get_or_load_small_image(pet.icon);
            if let Some(image) = image {
                let factor = image.source.w / image.width;
                let source = Rect::new(
                    image.source.x,
                    image.source.y + f32::from(pet.frame) * f32::from(pet.width) * factor,
                    f32::from(pet.width) * factor,
                    f32::from(pet.height) * factor,
                );
                if source.y + source.h <= image.source.y + image.source.h
                    && source.w <= image.source.w
                {
                    let camera = actor_layer_camera(state);
                    draw_texture_ex(
                        &image.texture,
                        pet.x as f32 - camera.x - f32::from(pet.width) / 2.0,
                        pet.paint_y(tick) as f32 - camera.y - f32::from(pet.height) / 2.0,
                        WHITE,
                        DrawTextureParams {
                            source: Some(source),
                            dest_size: Some(vec2(f32::from(pet.width), f32::from(pet.height))),
                            flip_x: pet.dir != 1,
                            ..Default::default()
                        },
                    );
                }
            } else if assets.take_missing_icon_request(i32::from(pet.icon)) {
                net.send(build_request_icon(i32::from(pet.icon)));
            }
        }
    }
}

pub fn draw_small_image_transformed(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    small_id: i16,
    x: f32,
    y: f32,
    transform: u8,
) -> bool {
    if small_id <= 0 {
        return false;
    }
    let (rotation, flip_x, flip_y) = crate::combat::transform_to_rotation_and_flips(transform);
    if let Some(image) = assets.get_or_load_small_image(small_id) {
        let draw_x = x - image.width * 0.5;
        let draw_y = y - image.height * 0.5;
        draw_texture_ex(
            &image.texture,
            draw_x,
            draw_y,
            WHITE,
            DrawTextureParams {
                source: Some(image.source),
                dest_size: Some(vec2(image.width, image.height)),
                rotation,
                flip_x,
                flip_y,
                pivot: Some(vec2(x, y)),
            },
        );
        true
    } else {
        if assets.take_missing_icon_request(i32::from(small_id)) {
            net.send(build_request_icon(i32::from(small_id)));
        }
        false
    }
}

fn draw_small_image_scaled(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    small_id: i16,
    cx: f32,
    cy: f32,
    dest_w: f32,
    dest_h: f32,
    rotation: f32,
    flip_x: bool,
    alpha: f32,
) -> bool {
    if small_id <= 0 || alpha <= 0.01 || dest_w <= 0.5 || dest_h <= 0.5 {
        return false;
    }
    if let Some(image) = assets.get_or_load_small_image(small_id) {
        draw_texture_ex(
            &image.texture,
            cx - dest_w * 0.5,
            cy - dest_h * 0.5,
            Color::new(1.0, 1.0, 1.0, alpha.clamp(0.0, 1.0)),
            DrawTextureParams {
                source: Some(image.source),
                dest_size: Some(vec2(dest_w, dest_h)),
                rotation,
                flip_x,
                flip_y: false,
                pivot: Some(vec2(cx, cy)),
            },
        );
        true
    } else {
        if assets.take_missing_icon_request(i32::from(small_id)) {
            net.send(build_request_icon(i32::from(small_id)));
        }
        false
    }
}

/// Renders the stationary golden Hỏa Long Liên Hoàn (Fire Dragon Barrage) activation
/// effect (`22792..=22795` + `22805..=22811`) for players wearing Set Kích Hoạt Liên Hoàn.
fn draw_hoa_long_lien_hoan_effects(
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    world_size: Vec2,
) {
    // Pre-warm all 11 icon sprites silently whenever the local player has Set Liên Hoàn equipped
    // so the very first cast displays instantaneously without network pop-in.
    if GameState::equipment_has_lien_hoan_set(&state.player.equipment) {
        for id in crate::combat::HOA_LONG_ALL_ICONS {
            if assets.get_or_load_small_image(id).is_none()
                && assets.take_missing_icon_request(i32::from(id))
            {
                net.send(build_request_icon(i32::from(id)));
            }
        }
    }
    if state.mod_config.reduce_effects || state.hoa_long_effects.is_empty() {
        return;
    }
    let camera = actor_layer_camera(state);
    for fx in &state.hoa_long_effects {
        let p = fx.progress();
        let dir_f = if fx.dir < 0 { -1.0_f32 } else { 1.0_f32 };
        let flip_x = fx.dir < 0;

        let cx = f32::from(fx.caster_x) - camera.x;
        let cy = f32::from(fx.caster_y) - camera.y;
        let tx = f32::from(fx.target_x) - camera.x;
        let ty = f32::from(fx.target_y) - camera.y;
        if cx.max(tx) < -140.0
            || cx.min(tx) > world_size.x + 140.0
            || cy.max(ty) < -140.0
            || cy.min(ty) > world_size.y + 140.0
        {
            continue;
        }

        let origin = vec2(cx + dir_f * 16.0, cy - 22.0);
        let impact = vec2(tx, ty - 20.0);
        let delta = impact - origin;
        let dist = delta.length().max(24.0);
        let aim_rot = if flip_x {
            (-delta.y).atan2(-delta.x)
        } else {
            delta.y.atan2(delta.x)
        };
        let unit = delta / dist;

        // Ground golden-cyan energy rings under stationary caster's feet
        let ring_alpha = (1.0 - p * 0.7).clamp(0.0, 0.85);
        let ring_pulse = 1.0 + 0.16 * (f32::from(fx.tick) * 0.85).sin();
        draw_ellipse_lines(
            cx,
            cy + 1.0,
            24.0 * ring_pulse,
            6.0 * ring_pulse,
            0.0,
            1.6,
            Color::new(1.0, 0.82, 0.12, ring_alpha),
        );
        draw_ellipse_lines(
            cx,
            cy + 1.0,
            31.0 * ring_pulse,
            8.0 * ring_pulse,
            0.0,
            1.1,
            Color::new(0.55, 0.88, 1.0, ring_alpha * 0.72),
        );

        // Stationary golden warrior overlay (22793 -> 22794 -> 22795, always facing target!)
        let pose_fade = (1.0 - ((p - 0.78).max(0.0) / 0.22)).clamp(0.0, 1.0);
        let (pose_id, pose_w, pose_h) = if p < 0.15 {
            (crate::combat::HOA_LONG_POSE_ICONS[0], 30.0, 42.0)
        } else if p < 0.50 {
            match (fx.tick / 2) % 3 {
                0 => (crate::combat::HOA_LONG_POSE_ICONS[0], 30.0, 42.0),
                1 => (crate::combat::HOA_LONG_POSE_ICONS[1], 30.0, 48.0),
                _ => (crate::combat::HOA_LONG_POSE_ICONS[2], 28.0, 42.0),
            }
        } else {
            (crate::combat::HOA_LONG_POSE_ICONS[2], 30.0, 44.0)
        };
        if p >= 0.15 && p < 0.85 {
            // Fiery translucent afterimage behind stationary caster
            draw_small_image_scaled(
                assets,
                net,
                crate::combat::HOA_LONG_POSE_ICONS[1],
                cx - dir_f * 6.0,
                cy - 24.0,
                30.0,
                48.0,
                0.0,
                flip_x,
                0.42 * pose_fade,
            );
        }
        draw_small_image_scaled(
            assets,
            net,
            pose_id,
            cx + dir_f * 2.0,
            cy - pose_h * 0.48,
            pose_w,
            pose_h,
            0.0,
            flip_x,
            0.90 * pose_fade,
        );

        // Phase 1 (0.00..0.18): Spinning golden-lightning orb charge at fist
        if p < 0.55 {
            let orb_a = if p < 0.18 {
                0.92
            } else {
                (1.0 - (p - 0.18) / 0.37) * 0.85
            };
            let orb_sz = 28.0 + (p.min(0.25) / 0.25) * 18.0;
            draw_small_image_scaled(
                assets,
                net,
                crate::combat::HOA_LONG_ORB_ICON,
                origin.x,
                origin.y,
                orb_sz,
                orb_sz,
                f32::from(fx.tick) * 0.42 * dir_f,
                false,
                orb_a,
            );
        }

        // Phase 2 (0.10..0.80): Oversized golden slashes + piercing Fire-Lightning Lance beam!
        if (0.10..0.80).contains(&p) {
            let bp = ((p - 0.10) / 0.70).clamp(0.0, 1.0);
            let beam_a = (1.0 - (bp - 0.68).max(0.0) / 0.32).clamp(0.0, 1.0);
            let beam_len = (dist + 18.0).clamp(52.0, 185.0) * (0.45 + bp * 0.85).min(1.05);
            let beam_center = origin + unit * (beam_len * 0.5);
            draw_small_image_scaled(
                assets,
                net,
                crate::combat::HOA_LONG_BEAM_ICON,
                beam_center.x,
                beam_center.y,
                beam_len,
                50.0,
                aim_rot,
                flip_x,
                0.94 * beam_a,
            );

            let hit_step = (fx.tick / 3) as usize;
            let slash_id = if hit_step.is_multiple_of(2) {
                crate::combat::HOA_LONG_SLASH_R_ICON
            } else {
                crate::combat::HOA_LONG_SLASH_L_ICON
            };
            let slash_sz = 66.0 + (bp * 28.0);
            let slash_rot = if hit_step.is_multiple_of(2) {
                -0.25
            } else {
                0.28
            };
            draw_small_image_scaled(
                assets,
                net,
                slash_id,
                impact.x - dir_f * 6.0,
                impact.y,
                slash_sz,
                slash_sz,
                slash_rot * dir_f,
                flip_x,
                0.94 * beam_a,
            );
        }

        // Phase 3 (0.65..1.00): Giant Golden X-Cross + Lightning Orb Explosion on target!
        if p >= 0.65 {
            let fp = ((p - 0.65) / 0.35).clamp(0.0, 1.0);
            let fade = (1.0 - fp).clamp(0.0, 1.0);
            let x_sz = 74.0 + fp * 38.0;
            draw_small_image_scaled(
                assets,
                net,
                crate::combat::HOA_LONG_XCROSS_ICON,
                impact.x,
                impact.y,
                x_sz,
                x_sz,
                fp * 0.32 * dir_f,
                false,
                fade,
            );
            draw_small_image_scaled(
                assets,
                net,
                crate::combat::HOA_LONG_ORB_ICON,
                impact.x,
                impact.y,
                50.0 + fp * 28.0,
                50.0 + fp * 28.0,
                -fp * 2.2 * dir_f,
                false,
                fade * 0.88,
            );
        }
    }
}

fn draw_skill_overlays(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    attack: &crate::combat::AttackState,
    cx: f32,
    cy: f32,
    dir: i8,
) {
    for overlay in attack.overlays.iter().flatten() {
        let Some(info) = assets
            .get_effect(overlay.effect_id)
            .and_then(|effect| effect.arr_ef_info.get(overlay.frame))
            .copied()
        else {
            continue;
        };
        let offset = f32::from(overlay.dx) + f32::from(info.dx);
        let x = cx + offset * if dir < 0 { -1.0 } else { 1.0 };
        let y = cy + f32::from(overlay.dy) + f32::from(info.dy);
        draw_small_image_transformed(assets, net, info.id_img, x, y, if dir < 0 { 2 } else { 0 });
    }
}

fn draw_combat_projectiles(state: &GameState, assets: &mut AssetStore, net: &mut NetworkSession) {
    let camera = actor_layer_camera(state);

    for dart in &state.darts {
        let camera = if dart.is_monster {
            vec2(state.camera_x, state.camera_y)
        } else {
            camera
        };
        let Some(info_meta) = assets.get_dart(dart.dart_type).map(|info| {
            let dir_idx =
                crate::combat::find_dir_index_from_angle(crate::combat::fixangle(360 - dart.angle));
            let frame_idx = crate::combat::FRAME[dir_idx] as usize;
            let trans = crate::combat::TRANSFORM[dir_idx];
            let head_border_id = (!info.head_border.is_empty())
                .then(|| {
                    let row = (state.simulation_tick as usize) % info.head_border.len();
                    info.head_border[row].get(frame_idx).copied()
                })
                .flatten();
            let head_id = (!info.head.is_empty())
                .then(|| {
                    let row = (state.simulation_tick as usize) % info.head.len();
                    info.head[row].get(frame_idx).copied()
                })
                .flatten();
            (
                trans,
                head_border_id,
                head_id,
                !info.tail_border.is_empty(),
                !info.tail.is_empty(),
                info.xd_percent.max(0) as u32,
            )
        }) else {
            continue;
        };
        let (trans, head_border_id, head_id, has_tail_border, has_tail, xd_percent) = info_meta;

        if dart.trails.len() > 1 && has_tail_border {
            let start = dart.trails.len() / 2;
            for trail in &dart.trails[start..] {
                if let Some(id) = assets
                    .get_dart(dart.dart_type)
                    .and_then(|info| info.tail_border.get(trail.index).copied())
                {
                    let sx = f32::from(trail.x) - camera.x;
                    let sy = f32::from(trail.y) - camera.y;
                    draw_small_image_transformed(assets, net, id, sx, sy, 0);
                }
            }
        }

        let sx = f32::from(dart.x) - camera.x;
        let sy = f32::from(dart.y) - camera.y;

        if state.mod_config.enhanced_combat_fx && !state.mod_config.reduce_effects {
            let pulse = 1.0 + 0.14 * ((state.simulation_tick as f32 * 0.65).sin());
            let (outer, inner) = if dart.is_monster {
                (
                    Color::from_rgba(255, 72, 48, 52),
                    Color::from_rgba(255, 196, 120, 92),
                )
            } else {
                (
                    Color::from_rgba(92, 205, 255, 56),
                    Color::from_rgba(255, 248, 180, 96),
                )
            };
            // Continuous luminous energy beam ribbon connecting recent trail nodes for player Ki blasts
            if !dart.is_monster && dart.trails.len() >= 2 {
                let start = dart.trails.len().saturating_sub(6);
                let mut prev = vec2(
                    f32::from(dart.trails[start].x) - camera.x,
                    f32::from(dart.trails[start].y) - camera.y,
                );
                for trail in &dart.trails[start + 1..] {
                    let next = vec2(f32::from(trail.x) - camera.x, f32::from(trail.y) - camera.y);
                    draw_line(
                        prev.x,
                        prev.y,
                        next.x,
                        next.y,
                        9.0,
                        Color::from_rgba(84, 198, 255, 78),
                    );
                    draw_line(
                        prev.x,
                        prev.y,
                        next.x,
                        next.y,
                        4.0,
                        Color::from_rgba(255, 252, 218, 150),
                    );
                    prev = next;
                }
                draw_line(
                    prev.x,
                    prev.y,
                    sx,
                    sy,
                    10.5,
                    Color::from_rgba(96, 212, 255, 95),
                );
                draw_line(
                    prev.x,
                    prev.y,
                    sx,
                    sy,
                    4.8,
                    Color::from_rgba(255, 255, 232, 185),
                );
            }
            draw_circle(sx, sy, 18.0 * pulse, outer);
            draw_circle(sx, sy, 9.5 * pulse, inner);
        }

        if let Some(id) = head_border_id {
            draw_small_image_transformed(assets, net, id, sx, sy, trans);
        }

        if has_tail {
            for trail in &dart.trails {
                if let Some(id) = assets
                    .get_dart(dart.dart_type)
                    .and_then(|info| info.tail.get(trail.index).copied())
                {
                    let tx = f32::from(trail.x) - camera.x;
                    let ty = f32::from(trail.y) - camera.y;
                    draw_small_image_transformed(assets, net, id, tx, ty, 0);
                }
            }
        }

        if let Some(id) = head_id {
            draw_small_image_transformed(assets, net, id, sx, sy, trans);
        }
        if xd_percent > 0 && !state.mod_config.reduce_effects {
            for (index, trail) in dart.trails.iter().enumerate() {
                let roll = (state.simulation_tick as u32)
                    .wrapping_mul(1664525)
                    .wrapping_add((i32::from(trail.x) as u32).wrapping_mul(1013904223))
                    .wrapping_add(index as u32)
                    % 100;
                if roll < xd_percent {
                    let spark_id = assets.get_dart(dart.dart_type).and_then(|info| {
                        let sparks = if state.simulation_tick % 2 == 0 {
                            &info.xd1
                        } else {
                            &info.xd2
                        };
                        sparks.get(trail.index).copied()
                    });
                    if let Some(id) = spark_id {
                        draw_small_image_transformed(
                            assets,
                            net,
                            id,
                            f32::from(trail.x) - camera.x,
                            f32::from(trail.y) - camera.y,
                            0,
                        );
                    }
                }
            }
        }
    }

    for arrow in &state.arrows {
        let dx = i32::from(arrow.ax_to) - i32::from(arrow.ax);
        let dy = i32::from(arrow.ay_to) - i32::from(arrow.ay);
        let ang = crate::combat::angle(dx, -dy);
        let dir_idx = crate::combat::find_dir_index_from_angle(ang);
        let frame_idx = (crate::combat::FRAME[dir_idx] as usize) % 3;
        let trans = crate::combat::TRANSFORM[dir_idx];
        let Some(img_id) = assets
            .get_arrow(arrow.arrow_type as i16 + 1)
            .map(|paint| paint.img_id[frame_idx])
        else {
            continue;
        };

        let sx = f32::from(arrow.ax) - camera.x;
        let sy = f32::from(arrow.ay) - camera.y;
        if state.mod_config.enhanced_combat_fx && !state.mod_config.reduce_effects {
            let len = ((dx * dx + dy * dy) as f32).sqrt().max(1.0);
            let ux = dx as f32 / len;
            let uy = dy as f32 / len;
            draw_line(
                sx - ux * 22.0,
                sy - uy * 22.0,
                sx,
                sy,
                4.0,
                Color::from_rgba(120, 224, 255, 110),
            );
            draw_line(
                sx - ux * 13.0,
                sy - uy * 13.0,
                sx,
                sy,
                2.0,
                Color::from_rgba(255, 252, 210, 175),
            );
            draw_circle(sx, sy, 8.5, Color::from_rgba(130, 232, 255, 72));
        }
        draw_small_image_transformed(assets, net, img_id, sx, sy, trans);
    }
}

/// Renders kinetic hit flashes, diagonal energy slashes, radial sparks, and critical shockwave
/// rings whenever attacks connect (respects `enhanced_combat_fx` & `reduce_effects`).
fn draw_attack_impacts(state: &GameState, world_size: Vec2) {
    if !state.mod_config.enhanced_combat_fx
        || state.mod_config.reduce_effects
        || state.attack_impacts.is_empty()
    {
        return;
    }
    let camera = actor_layer_camera(state);
    for impact in &state.attack_impacts {
        let sx = f32::from(impact.x) - camera.x;
        let sy = f32::from(impact.y) - camera.y;
        if sx < -90.0 || sx > world_size.x + 90.0 || sy < -90.0 || sy > world_size.y + 90.0 {
            continue;
        }
        let progress =
            (f32::from(impact.tick) / f32::from(impact.max_ticks.max(1))).clamp(0.0, 1.0);
        let fade = 1.0 - progress;
        let alpha = (fade * fade).clamp(0.0, 1.0);
        let base_angle = ((impact.seed % 360) as f32).to_radians();

        // 1. Expanding shockwave ring (bold golden ring on crit, subtle orange burst on normal hit)
        if impact.critical {
            let ring_r = 10.0 + progress * 34.0;
            draw_circle_lines(
                sx,
                sy,
                ring_r,
                2.6 * fade + 0.6,
                Color::new(1.0, 0.88, 0.22, alpha * 0.92),
            );
            draw_circle_lines(
                sx,
                sy,
                ring_r * 0.66,
                1.5 * fade + 0.4,
                Color::new(1.0, 0.98, 0.82, alpha * 0.85),
            );
        } else {
            let ring_r = 6.0 + progress * 18.0;
            draw_circle_lines(
                sx,
                sy,
                ring_r,
                1.6 * fade + 0.4,
                Color::new(1.0, 0.64, 0.16, alpha * 0.72),
            );
        }

        // 2. Kinetic hit core flash + slash streaks during early impact frames
        if progress < 0.58 {
            let flash_alpha = (1.0 - progress / 0.58).clamp(0.0, 1.0);
            let core_r = if impact.critical { 15.0 } else { 9.5 } * (1.0 - progress * 0.45);
            draw_circle(
                sx,
                sy,
                core_r,
                if impact.critical {
                    Color::new(1.0, 0.94, 0.42, flash_alpha * 0.65)
                } else {
                    Color::new(1.0, 0.72, 0.24, flash_alpha * 0.52)
                },
            );
            draw_circle(
                sx,
                sy,
                core_r * 0.48,
                Color::new(1.0, 1.0, 0.95, flash_alpha * 0.85),
            );

            let slash_len = if impact.critical { 26.0 } else { 17.0 } * (0.65 + progress);
            let c1 = base_angle.cos();
            let s1 = base_angle.sin();
            let slash_col = if impact.critical {
                Color::new(1.0, 0.95, 0.48, flash_alpha * 0.95)
            } else {
                Color::new(1.0, 0.76, 0.28, flash_alpha * 0.88)
            };
            draw_line(
                sx - c1 * slash_len,
                sy - s1 * slash_len,
                sx + c1 * slash_len,
                sy + s1 * slash_len,
                if impact.critical { 3.2 } else { 2.2 } * flash_alpha + 0.6,
                slash_col,
            );
            if impact.critical {
                let perp = base_angle + std::f32::consts::FRAC_PI_2;
                let c2 = perp.cos();
                let s2 = perp.sin();
                draw_line(
                    sx - c2 * slash_len * 0.85,
                    sy - s2 * slash_len * 0.85,
                    sx + c2 * slash_len * 0.85,
                    sy + s2 * slash_len * 0.85,
                    2.6 * flash_alpha + 0.5,
                    Color::new(1.0, 1.0, 0.88, flash_alpha * 0.9),
                );
            }
        }

        // 3. Radial flying energy sparks (zero allocation, deterministic from seed)
        let spark_count: u32 = if impact.critical { 8 } else { 5 };
        for i in 0..spark_count {
            let h = impact
                .seed
                .wrapping_mul(2_654_435_761)
                .wrapping_add(i.wrapping_mul(374_761_393));
            let theta = (i as f32 / spark_count as f32) * std::f32::consts::TAU
                + ((h & 0xFF) as f32 / 255.0) * 0.45;
            let speed = if impact.critical { 24.0 } else { 15.0 } + ((h >> 8) & 0x0F) as f32;
            let ease = 1.0 - (1.0 - progress) * (1.0 - progress);
            let dist = 4.0 + ease * speed;
            let tail = (dist - (if impact.critical { 7.5 } else { 5.0 }) * fade).max(0.0);
            let ct = theta.cos();
            let st = theta.sin();
            let spark_color = if impact.critical {
                if i % 2 == 0 {
                    Color::new(1.0, 0.95, 0.38, alpha)
                } else {
                    Color::new(1.0, 0.58, 0.14, alpha)
                }
            } else {
                Color::new(1.0, 0.72, 0.2, alpha * 0.9)
            };
            draw_line(
                sx + ct * tail,
                sy + st * tail,
                sx + ct * dist,
                sy + st * dist,
                if impact.critical { 2.0 } else { 1.5 },
                spark_color,
            );
        }
    }
}

/// Renders ghostly dark-violet & spectral-cyan soul wisps curving from slain mobs straight into
/// the Vạn Hồn Phiên banner, plus a soul-absorption shockwave burst on the flag upon arrival.
fn draw_van_hon_phien_soul_effects(state: &GameState, world_size: Vec2) {
    if state.mod_config.reduce_effects
        || (state.soul_wisps.is_empty() && state.soul_bursts.is_empty())
    {
        return;
    }
    let camera = actor_layer_camera(state);
    let margin = 120.0;

    // 1. Flying soul wisps with 10-segment smoky violet-obsidian trails & ghostly cyan cores
    for wisp in &state.soul_wisps {
        if wisp.delay_ticks > 0 || wisp.done() {
            continue;
        }
        let (tx, ty) = state
            .van_hon_phien_flag_anchor(wisp.target_player_id)
            .unwrap_or((wisp.fallback_x, wisp.fallback_y));
        let head_t = wisp.progress();
        let (hx_world, hy_world) = wisp.position_at(head_t, tx, ty);
        let hx = hx_world - camera.x;
        let hy = hy_world - camera.y;
        if hx < -margin || hx > world_size.x + margin || hy < -margin || hy > world_size.y + margin {
            continue;
        }

        let entry_fade = (head_t * 5.0).clamp(0.0, 1.0);
        let scale = if wisp.is_primary { 1.12 } else { 0.86 };

        const SEGMENTS: usize = 10;
        let mut prev = (hx, hy);
        for step in 1..=SEGMENTS {
            let frac = step as f32 / SEGMENTS as f32;
            let sample_t = (head_t - frac * 0.34).max(0.0);
            let (px_w, py_w) = wisp.position_at(sample_t, tx, ty);
            let curr = (px_w - camera.x, py_w - camera.y);
            let tail_fade = (1.0 - frac).powf(1.35) * entry_fade;

            // Outer dark-abyss shadow smoke ribbon
            draw_line(
                prev.0,
                prev.1,
                curr.0,
                curr.1,
                (8.6 * (1.0 - frac * 0.72)) * scale,
                Color::new(0.18, 0.04, 0.32, tail_fade * 0.44),
            );
            // Mid spectral amethyst flame
            draw_line(
                prev.0,
                prev.1,
                curr.0,
                curr.1,
                (5.0 * (1.0 - frac * 0.75)) * scale,
                Color::new(0.62, 0.28, 1.0, tail_fade * 0.74),
            );
            // Inner ghostly cyan-white spirit filament
            if step <= 6 {
                let inner_fade = (1.0 - step as f32 / 6.0) * entry_fade;
                draw_line(
                    prev.0,
                    prev.1,
                    curr.0,
                    curr.1,
                    (2.4 * (1.0 - frac * 0.6)) * scale,
                    Color::new(0.72, 0.96, 1.0, inner_fade * 0.9),
                );
            }
            prev = curr;
        }

        // Glowing spirit head (dark-violet mist + spectral amethyst halo + ethereal white-cyan core)
        let pulse = 1.0 + 0.14 * (state.simulation_tick as f32 * 0.45 + wisp.phase).sin();
        draw_circle(
            hx,
            hy,
            9.5 * scale * pulse,
            Color::new(0.32, 0.08, 0.58, entry_fade * 0.36),
        );
        draw_circle(
            hx,
            hy,
            5.6 * scale * pulse,
            Color::new(0.68, 0.36, 1.0, entry_fade * 0.72),
        );
        draw_circle(
            hx,
            hy,
            3.1 * scale,
            Color::new(0.76, 0.96, 1.0, entry_fade * 0.94),
        );
        draw_circle(
            hx,
            hy,
            1.6 * scale,
            Color::new(0.98, 0.99, 1.0, entry_fade * 0.98),
        );
    }

    // 2. Arrival shockwave burst on the Vạn Hồn Phiên banner cloth
    for burst in &state.soul_bursts {
        if burst.done() {
            continue;
        }
        let (bx_world, by_world) = state
            .van_hon_phien_flag_anchor(burst.target_player_id)
            .unwrap_or((burst.fallback_x, burst.fallback_y));
        let bx = bx_world - camera.x;
        let by = by_world - camera.y;
        if bx < -margin || bx > world_size.x + margin || by < -margin || by > world_size.y + margin {
            continue;
        }
        let progress =
            (f32::from(burst.tick) / f32::from(burst.max_ticks.max(1))).clamp(0.0, 1.0);
        let fade = 1.0 - progress;
        let alpha = (fade * fade).clamp(0.0, 1.0);

        // Expanding dark-violet & ghostly-cyan absorption rings
        let outer_r = 5.0 + progress * 24.0;
        draw_circle_lines(
            bx,
            by,
            outer_r,
            2.4 * fade + 0.6,
            Color::new(0.56, 0.22, 0.96, alpha * 0.9),
        );
        let inner_r = 3.0 + progress * 16.0;
        draw_circle_lines(
            bx,
            by,
            inner_r,
            1.6 * fade + 0.4,
            Color::new(0.72, 0.95, 1.0, alpha * 0.88),
        );

        // Brief spectral flash right on the flag
        if progress < 0.55 {
            let flash = (1.0 - progress / 0.55).clamp(0.0, 1.0);
            draw_circle(
                bx,
                by,
                12.5 * (1.0 - progress * 0.4),
                Color::new(0.52, 0.16, 0.88, flash * 0.52),
            );
            draw_circle(
                bx,
                by,
                5.5 * (1.0 - progress * 0.35),
                Color::new(0.84, 0.98, 1.0, flash * 0.82),
            );
        }

        // 8 swirling shadow-spirit embers radiating around the Vạn Hồn Phiên flag
        let base_rot = ((burst.seed % 360) as f32).to_radians() + progress * 1.45;
        for i in 0..8_u32 {
            let angle = base_rot + (i as f32 / 8.0) * std::f32::consts::TAU;
            let dist = 4.0 + (1.0 - fade * fade) * (15.0 + ((burst.seed.wrapping_add(i * 19)) % 9) as f32);
            let ex = bx + angle.cos() * dist;
            let ey = by + angle.sin() * dist * 0.82 - progress * 5.0;
            let ember_col = if i % 2 == 0 {
                Color::new(0.74, 0.96, 1.0, alpha * 0.92)
            } else {
                Color::new(0.58, 0.24, 0.98, alpha * 0.88)
            };
            draw_circle(ex, ey, 2.2 * fade + 0.7, ember_col);
        }
    }
}

/// Draws glowing guide lines from the local player to every live Boss in the current zone
/// when `mod_config.show_boss_line` is enabled (C# `VuDang.lineboss`).
fn draw_boss_guide_lines(ui: &UiController, state: &GameState, world_size: Vec2) {
    if !state.mod_config.show_boss_line {
        return;
    }
    let camera = actor_layer_camera(state);
    let px = f32::from(state.player.x) - camera.x;
    let py = f32::from(state.player.y) - camera.y - 20.0;
    let pulse = 0.65 + 0.35 * ((state.simulation_tick as f32 * 0.35).sin());
    for remote in state.remote_players.values() {
        if !remote.is_boss_actor() || remote.hp <= 0 || state.transport.hidden.contains(&remote.id) {
            continue;
        }
        let bx = f32::from(remote.x) - camera.x;
        let by = f32::from(remote.y) - camera.y - 24.0;
        draw_line(
            px,
            py,
            bx,
            by,
            2.4,
            Color::new(1.0, 0.24, 0.18, 0.42 * pulse),
        );
        draw_line(px, py, bx, by, 1.1, Color::new(1.0, 0.9, 0.3, 0.85 * pulse));
        let cx = bx.clamp(24.0, world_size.x - 24.0);
        let cy = by.clamp(24.0, world_size.y - 24.0);
        draw_circle(cx, cy, 4.0, Color::new(1.0, 0.25, 0.15, 0.92));
        let dist = ((i32::from(remote.x) - i32::from(state.player.x)).abs()
            + (i32::from(remote.y) - i32::from(state.player.y)).abs())
            / TILE_SIZE;
        let mid_x = ((px + cx) * 0.5).clamp(32.0, world_size.x - 32.0);
        let mid_y = ((py + cy) * 0.5 - 6.0).clamp(16.0, world_size.y - 16.0);
        ui.outlined_text(&format!("{} ({dist}m)", remote.name), mid_x, mid_y, 7, GOLD);
    }
}

fn draw_server_effects(state: &GameState, assets: &mut AssetStore, net: &mut NetworkSession) {
    for eff in &state.server_effects {
        let camera = if eff.bottom_centered || eff.char_id.is_some() || eff.mob_idx.is_some() {
            actor_layer_camera(state)
        } else {
            vec2(state.camera_x, state.camera_y)
        };
        let frame_info = assets.get_effect(eff.eff_id).and_then(|e| {
            e.arr_ef_info
                .get(eff.frame_index.min(e.arr_ef_info.len().saturating_sub(1)))
                .copied()
        });
        let Some(frame_info) = frame_info else {
            continue;
        };
        let (bx, by) = if let Some(cid) = eff.char_id {
            if cid == state.player.id {
                (state.player.x, state.player.y)
            } else if let Some(p) = state.remote_players.get(&cid) {
                (p.x, p.y)
            } else {
                (eff.x, eff.y)
            }
        } else if let Some(mid) = eff.mob_idx {
            if let Some(m) = state.map.mob(mid) {
                (m.x, m.y)
            } else {
                (eff.x, eff.y)
            }
        } else {
            (eff.x, eff.y)
        };

        let sx = f32::from(bx) - camera.x;
        let sy = f32::from(by) - camera.y;
        if eff.bottom_centered {
            draw_small_image_anchored(
                assets,
                net,
                frame_info.id_img,
                sx,
                sy,
                false,
                vec2(0.5, 1.0),
            );
            continue;
        }
        let draw_x = sx + f32::from(frame_info.dx);
        let draw_y = sy + f32::from(frame_info.dy);
        draw_small_image_transformed(assets, net, frame_info.id_img, draw_x, draw_y, eff.trans);
    }
}

fn draw_ground_particles(state: &GameState, assets: &mut AssetStore) {
    if assets.low_graphics {
        return;
    }
    for (name, particle, flipped, actor_space) in state
        .dust
        .iter()
        .enumerate()
        .filter_map(|(index, particle)| {
            particle.map(|particle| {
                (
                    format!("e/d{index}{}", particle.frame),
                    particle,
                    false,
                    true,
                )
            })
        })
        .chain(state.splashes.iter().flatten().map(|particle| {
            (
                format!("e/sp{}", particle.frame / 2),
                *particle,
                particle.dir != 1,
                false,
            )
        }))
    {
        let camera = if actor_space {
            actor_layer_camera(state)
        } else {
            vec2(state.camera_x, state.camera_y)
        };
        if let Some(image) = assets.game_texture(&name) {
            draw_texture_ex(
                &image.texture,
                f32::from(particle.x) - camera.x - image.width() / 2.0,
                f32::from(particle.y) - camera.y - image.height() / 2.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(image.width(), image.height())),
                    flip_x: flipped,
                    ..Default::default()
                },
            );
        }
    }
}

fn draw_world_effects(
    state: &GameState,
    assets: &mut AssetStore,
    layer: Option<i8>,
    world_size: Vec2,
) {
    let camera = vec2(state.camera_x, state.camera_y);
    for effect in &state.world_effects {
        if effect.attached || effect.layer != layer {
            continue;
        }
        let (x, y) = if let Some(index) = effect.mob {
            state
                .map
                .mob(index)
                .map_or((effect.x, effect.y), |mob| (mob.x, mob.y))
        } else if let Some(id) = effect.character {
            if id == state.player.id {
                (state.player.x, state.player.y)
            } else {
                state
                    .remote_players
                    .get(&id)
                    .map_or((effect.x, effect.y), |player| (player.x, player.y))
            }
        } else {
            (effect.x, effect.y)
        };
        let fx = f32::from(x) - camera.x;
        let fy = f32::from(effect.paint_y(y, state.map.actor_y_offset())) - camera.y;
        if fx < -240.0 || fx > world_size.x + 240.0 || fy < -240.0 || fy > world_size.y + 240.0 {
            continue;
        }
        if let Some(sprite) = assets.get_world_effect(effect.id) {
            draw_composite_sprite(sprite, effect.frame, fx, fy, 1.0, effect.flipped);
        }
    }
}

/// Draws the iconic comic yellow-orange jagged explosion starburst left of critical hit numbers.
fn draw_crit_starburst(center: Vec2, radius: f32) {
    // 10 alternating outer/inner comic spike angles
    let angles: [(f32, f32); 10] = [
        (-2.65, 1.15),
        (-2.05, 0.44),
        (-1.55, 1.02),
        (-1.05, 0.42),
        (-0.55, 0.96),
        (0.0, 0.46),
        (0.55, 0.88),
        (1.25, 0.44),
        (2.05, 0.92),
        (2.85, 0.48),
    ];
    let make_pts = |c: Vec2, r: f32| -> [Vec2; 10] {
        std::array::from_fn(|i| {
            let (ang, mult) = angles[i];
            c + vec2(ang.cos() * r * mult, ang.sin() * r * mult)
        })
    };
    let shadow_pts = make_pts(center + vec2(1.4, 1.4), radius * 1.12);
    let outline_pts = make_pts(center, radius * 1.12);
    let fill_pts = make_pts(center, radius * 0.92);
    let inner_pts = make_pts(center + vec2(-0.5, -0.5), radius * 0.55);
    for i in 0..10 {
        let next = (i + 1) % 10;
        draw_triangle(
            center + vec2(1.4, 1.4),
            shadow_pts[i],
            shadow_pts[next],
            BLACK,
        );
    }
    for i in 0..10 {
        let next = (i + 1) % 10;
        draw_triangle(center, outline_pts[i], outline_pts[next], BLACK);
    }
    for i in 0..10 {
        let next = (i + 1) % 10;
        draw_triangle(
            center,
            fill_pts[i],
            fill_pts[next],
            Color::from_rgba(255, 192, 18, 255),
        );
    }
    for i in 0..10 {
        let next = (i + 1) % 10;
        draw_triangle(
            center + vec2(-0.5, -0.5),
            inner_pts[i],
            inner_pts[next],
            Color::from_rgba(255, 246, 128, 255),
        );
    }
}

pub(crate) fn fly_text_style(color: crate::combat::FlyTextColor) -> (Color, f32) {
    match color {
        // Ảnh 1: Normal damage — comic orange-red
        crate::combat::FlyTextColor::Orange => (Color::from_rgba(255, 118, 18, 255), 13.5_f32),
        // Ảnh 1: Critical damage — bright comic golden-yellow + starburst icon
        crate::combat::FlyTextColor::Fatal => (Color::from_rgba(255, 242, 72, 255), 14.8_f32),
        // Ảnh 2: Tiềm năng / Sức mạnh — bright readable neon-mint green
        crate::combat::FlyTextColor::Green => (Color::from_rgba(52, 255, 108, 255), 12.5_f32),
        // Ảnh 3: Vàng — compact bright comic yellow
        crate::combat::FlyTextColor::Yellow => (Color::from_rgba(255, 244, 76, 255), 9.5_f32),
        crate::combat::FlyTextColor::Red => (Color::from_rgba(255, 58, 52, 255), 13.5_f32),
        crate::combat::FlyTextColor::Miss => (WHITE, 11.5_f32),
        crate::combat::FlyTextColor::Soul => (Color::from_rgba(204, 152, 255, 255), 11.5_f32),
    }
}

fn draw_fly_texts(ui: &UiController, state: &GameState, world_size: Vec2) {
    let camera = vec2(state.camera_x, state.camera_y);
    let fly_font = ui.font_for_hud();
    let enhanced = state.mod_config.enhanced_combat_fx && !state.mod_config.reduce_effects;
    for text in &state.fly_texts {
        let sx = f32::from(text.x) - camera.x;
        let sy = f32::from(text.y) - camera.y;
        if sx < -160.0 || sx > world_size.x + 160.0 || sy < -120.0 || sy > world_size.y + 120.0 {
            continue;
        }
        let is_crit = text.color == crate::combat::FlyTextColor::Fatal;
        let (base_color, base_size) = fly_text_style(text.color);
        let pop_mult = if enhanced && text.age < 5 {
            let t = f32::from(text.age) / 5.0;
            let peak = if is_crit { 0.36 } else { 0.16 };
            1.0 + peak * (1.0 - t) * (1.0 - t)
        } else {
            1.0
        };
        let alpha = if text.time > 17 {
            ((25.0 - f32::from(text.time)) / 8.0).clamp(0.15, 1.0)
        } else {
            1.0
        };
        let color = Color::new(
            base_color.r,
            base_color.g,
            base_color.b,
            base_color.a * alpha,
        );
        let outline_color = Color::new(0.0, 0.0, 0.0, alpha);
        let size = base_size * pop_mult;
        let scale = size / f32::from(FONT_RASTER_PX);
        let o = if base_size <= 10.5 {
            0.85_f32
        } else {
            1.15_f32
        };
        for (index, line) in text.text.lines().enumerate() {
            let line_y = sy + index as f32 * (size * 1.05);
            let metrics = measure_text(line, fly_font, FONT_RASTER_PX, scale);
            let left = sx - metrics.width * 0.5;
            if is_crit && index == 0 {
                draw_crit_starburst(vec2(left - size * 0.62, line_y - size * 0.34), size * 0.56);
            }
            // Crisp 5-pass comic black outline + drop shadow (40% fewer draw calls than 9-pass)
            for (dx, dy) in [
                (-o, -o * 0.55),
                (o, -o * 0.55),
                (-o, o * 0.55),
                (o, o * 0.55),
                (o * 1.15, o * 1.25),
            ] {
                draw_text_ex(
                    line,
                    left + dx,
                    line_y + dy,
                    TextParams {
                        font: fly_font,
                        font_size: FONT_RASTER_PX,
                        font_scale: scale,
                        color: outline_color,
                        ..Default::default()
                    },
                );
            }
            draw_text_ex(
                line,
                left,
                line_y,
                TextParams {
                    font: fly_font,
                    font_size: FONT_RASTER_PX,
                    font_scale: scale,
                    color,
                    ..Default::default()
                },
            );
        }
    }
}

pub fn draw_small_image(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    small_id: i16,
    x: f32,
    y: f32,
    flip_x: bool,
) -> bool {
    let anchor = if flip_x { vec2(1.0, 0.0) } else { Vec2::ZERO };
    draw_small_image_anchored(assets, net, small_id, x, y, flip_x, anchor)
}

pub(crate) fn draw_small_image_anchored(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    small_id: i16,
    x: f32,
    y: f32,
    flip_x: bool,
    anchor: Vec2,
) -> bool {
    draw_small_image_anchored_sized(assets, net, small_id, x, y, flip_x, anchor).is_some()
}

pub(crate) fn draw_small_image_anchored_sized(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    small_id: i16,
    x: f32,
    y: f32,
    flip_x: bool,
    anchor: Vec2,
) -> Option<Vec2> {
    if small_id <= 0 {
        return None;
    }
    if let Some(image) = assets.get_or_load_small_image(small_id) {
        let size = vec2(image.width, image.height);
        let draw_x = x - size.x * anchor.x;
        draw_texture_ex(
            &image.texture,
            draw_x,
            y - size.y * anchor.y,
            WHITE,
            DrawTextureParams {
                source: Some(image.source),
                dest_size: Some(size),
                flip_x,
                ..Default::default()
            },
        );
        return Some(size);
    }
    let id_i32 = i32::from(small_id);
    if assets.take_missing_icon_request(id_i32) {
        net.send(build_request_icon(id_i32));
    }
    None
}
#[cfg(target_os = "windows")]
fn left_mouse_button_down() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
        fn GetSystemMetrics(index: i32) -> i32;
    }
    const VK_LBUTTON: i32 = 0x01;
    const VK_RBUTTON: i32 = 0x02;
    const SM_SWAPBUTTON: i32 = 23;
    let vkey = unsafe {
        if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        }
    };
    let physically_down = unsafe { (GetAsyncKeyState(vkey) as u16 & 0x8000) != 0 };
    is_mouse_button_down(MouseButton::Left) && physically_down
}

#[cfg(not(target_os = "windows"))]
fn left_mouse_button_down() -> bool {
    is_mouse_button_down(MouseButton::Left)
}

fn handle_world_mouse_click(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    view: WorldView,
) {
    if state.active_panel != ActivePanel::None
        || state.modal_notice.is_some()
        || state.typed_input.is_some()
        || state.chat_input_open
        || (!ui.world_dragging_camera && ui.pointer_captured.get())
        || state.map.is_loading
    {
        ui.world_pointer_down = false;
        ui.world_dragging_camera = false;
        state.camera.set_manual_drag(false);
        ui.world_click = None;
        return;
    }
    if ui
        .world_click
        .as_ref()
        .is_some_and(|(when, _)| when.elapsed().as_millis() > 300)
    {
        if let Some((_, point)) = ui.world_click.take() {
            move_to_click(state, point.x as i16, point.y as i16);
        }
    }
    if is_mouse_button_released(MouseButton::Right) {
        let point = view.screen_to_world(pointer_pixels(), vec2(state.camera_x, state.camera_y));
        if focus_world_target(state, point.x as i16, point.y as i16) {
            if let Some(player_id) = state.target.player_id {
                let _ = net.send(crate::protocol::build_player_menu(player_id));
                return;
            }
        }
    }
    let pointer_logical = pointer_pixels() / view.scale;
    let left_down = left_mouse_button_down();
    if is_mouse_button_pressed(MouseButton::Left) {
        ui.world_pointer_down = true;
        ui.world_dragging_camera = false;
        ui.world_drag_start = pointer_logical;
        ui.world_drag_anchor = pointer_logical;
        ui.world_drag_cam_origin = state.camera.render_position(1.0);
    }
    // Port of C# `GameScr.checkDrag` (`Game1/GameScr.cs:3691-3779`)
    if ui.world_pointer_down && left_down {
        if !ui.world_dragging_camera
            && ((pointer_logical.x - ui.world_drag_start.x).abs() > 15.0
                || (pointer_logical.y - ui.world_drag_start.y).abs() > 15.0)
        {
            ui.world_dragging_camera = true;
            ui.world_drag_anchor = pointer_logical;
            ui.world_drag_cam_origin = state.camera.render_position(1.0);
            ui.world_click = None;
        }
        if ui.world_dragging_camera {
            let offset = pointer_logical - ui.world_drag_anchor;
            state.camera.set_drag_position(
                (ui.world_drag_cam_origin.x - offset.x).round() as i32,
                (ui.world_drag_cam_origin.y - offset.y).round() as i32,
            );
            let pos = state.camera.render_position(1.0);
            state.camera_x = pos.x;
            state.camera_y = pos.y;
        }
    }
    let released =
        is_mouse_button_released(MouseButton::Left) || (ui.world_pointer_down && !left_down);
    if !released || !ui.world_pointer_down {
        return;
    }
    ui.world_pointer_down = false;
    state.camera.set_manual_drag(false);
    let was_dragging = ui.world_dragging_camera
        || (pointer_logical.x - ui.world_drag_start.x).abs() > 15.0
        || (pointer_logical.y - ui.world_drag_start.y).abs() > 15.0;
    ui.world_dragging_camera = false;
    if was_dragging {
        ui.world_click = None;
        return;
    }
    let point = view.screen_to_world(pointer_pixels(), vec2(state.camera_x, state.camera_y));
    let clicks_npc = hit_test_world_npc(state, point.x as i16, point.y as i16).is_some();
    if !clicks_npc {
        if let Some(index) = waypoint_ui::hit_test(ui, state, point, view.scale) {
            ui.world_click = None;
            waypoint_ui::activate(state, net, index);
            return;
        }
    }
    let previous_target = (
        state.target.npc_index,
        state.target.mob_index,
        state.target.item_map_id,
        state.target.player_id,
        state.target.waypoint_index,
    );
    if state.mod_config.xmap_target.is_some() {
        crate::xmap::finish_xmap(state, Some("Đã hủy Xmap".to_owned()));
    }
    let selected = focus_world_target(state, point.x as i16, point.y as i16);
    if selected && state.map.npcs.iter().any(|npc| {
        state.target.npc_index == Some(npc.index) && state.mabu_egg_at(npc).is_some()
    }) {
        ui.world_click = None;
        interact_primary_target_skip_waypoint(state, net);
        return;
    }
    if magic_tree_ui::hit_test(ui, state, assets, point) {
        ui.world_click = None;
        magic_tree_ui::activate(state, net);
        return;
    }
    if selected {
        crate::gameplay::spawn_target_click_effect(state);
    }
    let same_target = selected
        && previous_target
            == (
                state.target.npc_index,
                state.target.mob_index,
                state.target.item_map_id,
                state.target.player_id,
                state.target.waypoint_index,
            );
    if same_target {
        ui.world_click = None;
        interact_primary_target_skip_waypoint(state, net);
    } else if selected {
        ui.world_click = None;
    } else if ui.world_click.take().is_some() {
        move_to_click(state, point.x as i16, point.y as i16);
    } else {
        ui.world_click = Some((crate::clock::Instant::now(), point));
    }
}

fn hit_test_world_npc(state: &GameState, wx: i16, wy: i16) -> Option<usize> {
    if let Some(npc) = state.map.npcs.iter().find(|npc| {
        state.mabu_egg_at(npc).is_some()
            && (i32::from(npc.x) - i32::from(wx)).abs() <= MABU_EGG_WIDTH / 2
            && (-4..=MABU_EGG_HEIGHT).contains(&(i32::from(npc.y) - i32::from(wy)))
    }) {
        return Some(npc.index);
    }
    state
        .map
        .npcs
        .iter()
        .filter(|npc| {
            npc.template_id != 50
                && state.npc_interactable(npc)
                && (i32::from(npc.x) - i32::from(wx)).abs() <= 41
                && (i32::from(npc.y) - 16 - i32::from(wy)).abs() <= 46
        })
        .min_by_key(|npc| {
            (i32::from(npc.x) - i32::from(wx)).abs() + (i32::from(npc.y) - i32::from(wy)).abs()
        })
        .map(|npc| npc.index)
}

fn focus_world_target(state: &mut GameState, wx: i16, wy: i16) -> bool {
    let actor_y = i32::from(wy) - i32::from(state.map.actor_y_offset());
    if let Some(npc_index) = hit_test_world_npc(state, wx, wy) {
        state.target = Default::default();
        state.target.npc_index = Some(npc_index);
    } else if let Some((index, _)) = state
        .map
        .waypoints
        .iter()
        .enumerate()
        .find(|(_, wp)| wx >= wp.min_x && wx <= wp.max_x && wy >= wp.min_y && wy <= wp.max_y)
    {
        state.target = Default::default();
        state.target.waypoint_index = Some(index);
    } else if let Some(mob) = state
        .map
        .mobs
        .iter()
        .filter(|mob| mob.hp > 0 && mob.status != 0 && mob.status != 1)
        .filter(|mob| {
            (i32::from(mob.x) - i32::from(wx)).abs() <= 46
                && (i32::from(mob.y) - 16 - actor_y).abs() <= 46
        })
        .min_by_key(|mob| {
            (i32::from(mob.x) - i32::from(wx)).abs() + (i32::from(mob.y) - actor_y).abs()
        })
    {
        state.target = Default::default();
        state.target.mob_index = Some(mob.index);
    } else if let Some(item) = state.map.items.iter().find(|item| {
        (i32::from(item.x) - i32::from(wx)).abs() <= 38 && (i32::from(item.y) - actor_y).abs() <= 38
    }) {
        state.target = Default::default();
        state.target.item_map_id = Some(item.item_map_id);
    } else if let Some(player) = state.remote_players.values().find(|player| {
        (i32::from(player.x) - i32::from(wx)).abs() <= 41
            && (i32::from(player.y) - 16 - actor_y).abs() <= 46
    }) {
        state.target = Default::default();
        state.target.player_id = Some(player.id);
    } else {
        return false;
    }
    true
}

fn draw_ui_texture(ui: &UiController, assets: &mut AssetStore, name: &str, rect: Rect) -> bool {
    let Some(image) = assets.game_texture(name) else {
        return false;
    };
    let position = snap_to_pixel(rect.point(), ui.view.scale);
    let size = snap_to_pixel(rect.size(), ui.view.scale);
    draw_texture_ex(
        &image.texture,
        position.x,
        position.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(size),
            ..Default::default()
        },
    );
    true
}

pub fn toggle_panel(state: &mut GameState, net: &mut NetworkSession, panel: ActivePanel) {
    if state.active_panel == ActivePanel::Trade {
        crate::trade::cancel(state, net);
        if state.active_panel == ActivePanel::Trade || panel == ActivePanel::Trade {
            return;
        }
    }
    state.item_dialog_open = false;
    state.clan.pending_kick_member = None;
    state.pending_bag_discard = None;
    if state.active_panel == panel {
        state.active_panel = ActivePanel::None;
        return;
    }
    if panel == ActivePanel::ZoneList {
        request_zone_list_for_menu(state, net);
    } else if panel == ActivePanel::CombatFlag {
        let _ = net.send(crate::protocol::build_combat_flag_menu());
    } else if panel == ActivePanel::Radar {
        let _ = net.send(build_radar_open());
    } else if panel == ActivePanel::Friends {
        let _ = net.send(crate::protocol::build_friend(0, -1));
    } else if panel == ActivePanel::Enemies {
        let _ = net.send(crate::protocol::build_enemy(0, -1));
    }
    state.active_panel = panel;
}

fn request_zone_list_for_menu(state: &mut GameState, net: &mut NetworkSession) {
    use crate::state::ZoneListRequest;
    if state.zone_list_request.is_some_and(ZoneListRequest::is_waiting) {
        return;
    }
    state.zone_list_request = Some(if net.send(build_open_zone_list()) {
        ZoneListRequest::Waiting(crate::clock::Instant::now())
    } else {
        ZoneListRequest::Failed
    });
}

fn draw_ui_icon(
    ui: &UiController,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    id: i16,
    rect: Rect,
) {
    if id < 0 {
        return;
    }
    if let Some(image) = assets.get_or_load_small_image(id) {
        let natural_size = vec2(image.width, image.height) * 2.0;
        let scale = (rect.w / natural_size.x)
            .min(rect.h / natural_size.y)
            .min(1.0);
        let size = snap_to_pixel(natural_size * scale, ui.view.scale);
        let position = snap_to_pixel(rect.center() - size * 0.5, ui.view.scale);
        draw_texture_ex(
            &image.texture,
            position.x,
            position.y,
            WHITE,
            DrawTextureParams {
                source: Some(image.source),
                dest_size: Some(size),
                ..Default::default()
            },
        );
    } else if assets.take_missing_icon_request(i32::from(id)) {
        net.send(build_request_icon(i32::from(id)));
    }
}

/// Port of C# `ChatTextField.cs` (`ChatTextField.paint`, `update`, `perform`) + `TField.cs`:
/// - Cream 9-slice `PopUp.paintPopUp(g, x, y, w, h, -1, true)` centered near bottom of screen.
/// - Forest-green `mFont.tahoma_7b_green2` header (`Chat` / `Chat thế giới` / `Chat với <tên>`),
///   plus a compact channel switcher pill (`Khu` / `Thế giới`) in the top-right header.
/// - Native `mainImage/myTexture2dtf` input field with focused golden frame, `"chat"` placeholder,
///   blinking purple caret, horizontal scroll, and native right-side `×` clear button.
/// - Native glossy orange C# command buttons below the input (`"OK"` on left, dynamic `"Đóng"` /
///   `"Xóa"` on right matching `ChatTextField.cs:176-183, 339-362`).
/// - Full PC & Mobile UX: drains opening trigger key, smooth Backspace hold-repeat, Ctrl+V paste,
///   Up/Down chat history recall, click-outside-to-close, and built-in Soft Keyboard in Mobile Mode.
fn draw_log_and_chat_bar(
    ui: &UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    sw: f32,
    sh: f32,
) {
    if !state.chat_input_open || state.modal_notice.is_some() || state.typed_input.is_some() {
        return;
    }

    let mobile_kb_visible =
        state.mod_config.mobile_mode && !state.mobile_touch.soft_keyboard_hidden;
    let kb_lift = if mobile_kb_visible { 198.0 } else { 0.0 };

    // Exact C# `ChatTextField.cs:91-126` proportions scaled to 2x UI space.
    let w = (sw - 32.0).min(460.0).max(280.0);
    let field_h = 42.0;
    let btn_w = ((w - 48.0) * 0.5).min(136.0).max(96.0);
    let btn_h = 40.0;
    let popup_h = 98.0;
    let popup_x = ((sw - w) * 0.5).round();
    let popup_y = (sh - popup_h - btn_h - 24.0 - kb_lift).max(16.0).round();
    let popup = Rect::new(popup_x, popup_y, w, popup_h);

    let left_btn = Rect::new(
        (popup.center().x - btn_w - 8.0).round(),
        (popup.bottom() + 6.0).round(),
        btn_w,
        btn_h,
    );
    let right_btn = Rect::new(
        (popup.center().x + 8.0).round(),
        (popup.bottom() + 6.0).round(),
        btn_w,
        btn_h,
    );

    // Block clicks from falling through to the world map while ChatTextField is open.
    ui.pointer_captured.set(true);

    // 1. Cream 9-slice C# popup frame (`PopUp.paintPopUp(g, x, y, w, h, -1, true)`)
    draw_csharp_popup_frame(ui, popup);

    // 2. Green C# header (`mFont.tahoma_7b_green2`) + compact channel switcher pill
    let font_ref = ui.legacy_fonts[1]
        .as_ref()
        .map(|(f, _)| f)
        .or(ui.font.as_ref());
    let header_title = match state.chat_channel {
        crate::state::ChatChannel::Zone => "Chat".to_owned(),
        crate::state::ChatChannel::Global => "Chat thế giới".to_owned(),
        crate::state::ChatChannel::Private(pid) => {
            let target_name = state
                .remote_players
                .get(&pid)
                .map(|p| p.name.clone())
                .or_else(|| {
                    state
                        .global_chat_feed
                        .iter()
                        .rev()
                        .find(|m| m.player_id == pid)
                        .map(|m| m.sender.clone())
                })
                .unwrap_or_else(|| format!("#{pid}"));
            format!("Chat với {target_name}")
        }
    };
    let field_x = popup.x + 18.0;
    let field_w = popup.w - 36.0;
    draw_text_ex(
        &header_title,
        field_x.round(),
        (popup.y + 30.0).round(),
        TextParams {
            font: font_ref,
            font_size: FONT_RASTER_PX,
            font_scale: ui.ui_font_scale(16.0, true),
            color: Color::from_rgba(18, 118, 28, 255),
            ..Default::default()
        },
    );

    // Compact channel pill aligned to right of header so user can switch Khu <-> Thế giới cleanly
    let ch_label = match state.chat_channel {
        crate::state::ChatChannel::Zone => "Khu ▼",
        crate::state::ChatChannel::Global => "Thế giới ▼",
        crate::state::ChatChannel::Private(_) => "Riêng ▼",
    };
    let ch_w = 88.0;
    let ch_rect = Rect::new(popup.right() - 18.0 - ch_w, popup.y + 11.0, ch_w, 24.0);
    let ch_hovered = ch_rect.contains(ui.pointer());
    let ch_bg = match state.chat_channel {
        crate::state::ChatChannel::Zone => {
            if ch_hovered {
                Color::from_rgba(184, 132, 70, 245)
            } else {
                Color::from_rgba(154, 108, 56, 235)
            }
        }
        crate::state::ChatChannel::Global => {
            if ch_hovered {
                Color::from_rgba(196, 72, 42, 245)
            } else {
                Color::from_rgba(168, 52, 28, 235)
            }
        }
        crate::state::ChatChannel::Private(_) => {
            if ch_hovered {
                Color::from_rgba(52, 118, 198, 245)
            } else {
                Color::from_rgba(38, 96, 168, 235)
            }
        }
    };
    draw_rectangle(ch_rect.x, ch_rect.y, ch_rect.w, ch_rect.h, ch_bg);
    draw_rectangle_lines(
        ch_rect.x,
        ch_rect.y,
        ch_rect.w,
        ch_rect.h,
        1.0,
        Color::from_rgba(92, 52, 18, 255),
    );
    let ch_scale = ui.ui_font_scale(13.0, true);
    let ch_tw = measure_text(ch_label, font_ref, FONT_RASTER_PX, ch_scale).width;
    draw_text_ex(
        ch_label,
        (ch_rect.center().x - ch_tw * 0.5).round(),
        (ch_rect.y + 16.5).round(),
        TextParams {
            font: font_ref,
            font_size: FONT_RASTER_PX,
            font_scale: ch_scale,
            color: WHITE,
            ..Default::default()
        },
    );
    if ui.pointer_tapped(ch_rect) {
        state.chat_channel = match state.chat_channel {
            crate::state::ChatChannel::Zone => crate::state::ChatChannel::Global,
            crate::state::ChatChannel::Global => crate::state::ChatChannel::Zone,
            crate::state::ChatChannel::Private(_) => crate::state::ChatChannel::Zone,
        };
    }

    // 3. Native C# `TField.paintInputTf` (`mainImage/myTexture2dtf`)
    let field_rect = Rect::new(field_x, popup.y + 42.0, field_w, field_h);
    let cleared = draw_csharp_tfield(
        ui,
        assets,
        field_rect,
        &state.chat_input,
        "chat",
        true,
        false,
        state.tick,
    );
    if cleared {
        state.chat_input.clear();
        state.chat_history_cursor = None;
    }

    // 4. Native glossy orange C# `"OK"` (left) and dynamic `"Đóng"` / `"Xóa"` (right)
    let mut submit_now = draw_csharp_command_btn(ui, assets, left_btn, "OK");
    let right_label = if state.chat_input.is_empty() {
        "Đóng"
    } else {
        "Xóa"
    };
    let clicked_right = draw_csharp_command_btn(ui, assets, right_btn, right_label);
    if clicked_right {
        if state.chat_input.is_empty() {
            state.close_chat();
            return;
        }
        state.chat_input.pop();
        state.chat_history_cursor = None;
    }

    // 5. Mobile Soft Keyboard
    let mut soft_kb_rect: Option<Rect> = None;
    if state.mod_config.mobile_mode {
        if mobile_kb_visible {
            soft_kb_rect = Some(Rect::new(0.0, sh - kb_lift - 8.0, sw, kb_lift + 8.0));
        }
        if !cfg!(target_arch = "wasm32")
            && let Some(ev) = crate::mobile_touch::draw_soft_keyboard(ui, state, sw, sh, false)
        {
            match ev {
                crate::mobile_touch::SoftKeyEvent::Char(ch) => {
                    if state.chat_input.chars().count() < 80 {
                        state.chat_input.push(ch);
                        state.chat_history_cursor = None;
                    }
                }
                crate::mobile_touch::SoftKeyEvent::Backspace => {
                    state.chat_input.pop();
                    state.chat_history_cursor = None;
                }
                crate::mobile_touch::SoftKeyEvent::Submit => submit_now = true,
                crate::mobile_touch::SoftKeyEvent::Close => {
                    state.close_chat();
                    return;
                }
            }
        }
    }

    // 6. Click outside popup (and outside buttons / soft keyboard) closes chat (`onCancelChat`)
    if state.tick > state.chat_opened_tick && is_mouse_button_released(MouseButton::Left) {
        let ptr = ui.pointer();
        let inside_chat = popup.contains(ptr)
            || left_btn.contains(ptr)
            || right_btn.contains(ptr)
            || soft_kb_rect.is_some_and(|kb| kb.contains(ptr))
            || crate::mobile_touch::pointer_in_android_ime_bar(
                sw,
                state.mobile_touch.os_keyboard_open,
                ptr,
            );
        if !inside_chat {
            state.close_chat();
            return;
        } else if popup.contains(ptr) {
            crate::mobile_touch::reopen_os_keyboard(state);
        }
    }

    // 7. Physical keyboard input (ignore leaked trigger char on the exact frame chat opened)
    let just_opened = state.tick == state.chat_opened_tick;
    let ctrl_down = is_key_down(KeyCode::LeftControl)
        || is_key_down(KeyCode::RightControl)
        || is_key_down(KeyCode::LeftSuper)
        || is_key_down(KeyCode::RightSuper);
    if just_opened {
        while get_char_pressed().is_some() {}
    } else {
        if ctrl_down && is_key_pressed(KeyCode::V) {
            if let Some(pasted) = macroquad::miniquad::window::clipboard_get() {
                for ch in pasted.chars() {
                    if state.chat_input.chars().count() >= 80 {
                        break;
                    }
                    if !ch.is_control() {
                        state.chat_input.push(ch);
                    }
                }
                state.chat_history_cursor = None;
            }
        }
        while let Some(ch) = get_char_pressed() {
            if ch == crate::text_edit::IME_BACKSPACE_CHAR {
                state.chat_input.pop();
                state.chat_history_cursor = None;
            } else if !ch.is_control() && state.chat_input.chars().count() < 80 {
                state.chat_input.push(ch);
                state.chat_history_cursor = None;
            }
        }
        // Smooth Backspace press + hold-repeat (Ctrl+Backspace clears all)
        if is_key_pressed(KeyCode::Backspace) {
            if ctrl_down {
                state.chat_input.clear();
            } else {
                state.chat_input.pop();
            }
            state.chat_history_cursor = None;
            let now = crate::clock::Instant::now();
            state.chat_backspace_held_since = Some(now);
            state.chat_backspace_last_repeat = Some(now);
        } else if is_key_down(KeyCode::Backspace) {
            let now = crate::clock::Instant::now();
            if let Some(since) = state.chat_backspace_held_since {
                let repeat_due = state.chat_backspace_last_repeat.is_none_or(|last| {
                    now.duration_since(last) >= std::time::Duration::from_millis(45)
                });
                if now.duration_since(since) >= std::time::Duration::from_millis(340) && repeat_due
                {
                    state.chat_input.pop();
                    state.chat_history_cursor = None;
                    state.chat_backspace_last_repeat = Some(now);
                }
            }
        } else {
            state.chat_backspace_held_since = None;
            state.chat_backspace_last_repeat = None;
        }

        // Up / Down recall recently sent messages or commands
        if is_key_pressed(KeyCode::Up) && !state.chat_history.is_empty() {
            let next_idx = match state.chat_history_cursor {
                None => 0,
                Some(idx) => (idx + 1).min(state.chat_history.len() - 1),
            };
            state.chat_history_cursor = Some(next_idx);
            if let Some(entry) = state.chat_history.get(next_idx) {
                state.chat_input = entry.clone();
            }
        } else if is_key_pressed(KeyCode::Down) {
            match state.chat_history_cursor {
                Some(0) => {
                    state.chat_history_cursor = None;
                    state.chat_input.clear();
                }
                Some(idx) => {
                    let next_idx = idx - 1;
                    state.chat_history_cursor = Some(next_idx);
                    if let Some(entry) = state.chat_history.get(next_idx) {
                        state.chat_input = entry.clone();
                    }
                }
                None => {}
            }
        }
    }

    if submit_now
        || (!just_opened && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)))
    {
        let text = std::mem::take(&mut state.chat_input);
        state.close_chat();
        if !text.trim().is_empty() {
            state.record_chat_history(&text);
            submit_chat_or_command(state, net, &text);
        }
    } else if is_key_pressed(KeyCode::Escape) {
        state.close_chat();
    }
}

/// Draws a 9-slice C# `PopUp.paintPopUp(g, x, y, w, h, -1, true)` cream dialog frame.
fn draw_csharp_popup_frame(ui: &UiController, rect: Rect) {
    let edge = 20.0;
    draw_rectangle(
        rect.x + edge,
        rect.y + edge,
        (rect.w - edge * 2.0).max(0.0),
        (rect.h - edge * 2.0).max(0.0),
        Color::from_rgba(255, 233, 199, 255),
    );
    if let Some(image) = &ui.popup_skin {
        let source_edge = image.texture.width();
        for (frame, destination) in [
            (0, Rect::new(rect.x, rect.y, edge, edge)),
            (
                1,
                Rect::new(rect.x + edge, rect.y, (rect.w - edge * 2.0).max(0.0), edge),
            ),
            (2, Rect::new(rect.right() - edge, rect.y, edge, edge)),
            (
                3,
                Rect::new(rect.x, rect.y + edge, edge, (rect.h - edge * 2.0).max(0.0)),
            ),
            (
                4,
                Rect::new(
                    rect.right() - edge,
                    rect.y + edge,
                    edge,
                    (rect.h - edge * 2.0).max(0.0),
                ),
            ),
            (5, Rect::new(rect.x, rect.bottom() - edge, edge, edge)),
            (
                6,
                Rect::new(
                    rect.x + edge,
                    rect.bottom() - edge,
                    (rect.w - edge * 2.0).max(0.0),
                    edge,
                ),
            ),
            (
                7,
                Rect::new(rect.right() - edge, rect.bottom() - edge, edge, edge),
            ),
        ] {
            draw_texture_ex(
                &image.texture,
                destination.x,
                destination.y,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(
                        0.0,
                        frame as f32 * source_edge,
                        source_edge,
                        source_edge,
                    )),
                    dest_size: Some(destination.size()),
                    ..Default::default()
                },
            );
        }
    } else {
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            2.0,
            Color::from_rgba(120, 74, 30, 255),
        );
    }
}

/// Draws a native C# `TField.paintInputTf` (`mainImage/myTexture2dtf`) input field.
fn draw_csharp_tfield(
    ui: &UiController,
    assets: &mut AssetStore,
    rect: Rect,
    value: &str,
    placeholder: &str,
    focused: bool,
    password: bool,
    tick: u64,
) -> bool {
    if let Some(image) = assets.game_texture("mainImage/myTexture2dtf") {
        let zoom = f32::from(image.zoom).max(1.0);
        let row = if focused { 81.0 } else { 0.0 };
        let cap_w = (29.0 * (rect.h / 27.0)).min(rect.w * 0.45);
        let left_src = Rect::new(0.0, row * zoom, 29.0 * zoom, 27.0 * zoom);
        let mid_src = Rect::new(0.0, (row + 27.0) * zoom, 29.0 * zoom, 27.0 * zoom);
        let right_src = Rect::new(0.0, (row + 54.0) * zoom, 29.0 * zoom, 27.0 * zoom);
        draw_texture_ex(
            &image.texture,
            rect.x,
            rect.y,
            WHITE,
            DrawTextureParams {
                source: Some(left_src),
                dest_size: Some(vec2(cap_w, rect.h)),
                ..Default::default()
            },
        );
        let mid_w = (rect.w - cap_w * 2.0).max(0.0);
        if mid_w > 0.0 {
            draw_texture_ex(
                &image.texture,
                rect.x + cap_w,
                rect.y,
                WHITE,
                DrawTextureParams {
                    source: Some(mid_src),
                    dest_size: Some(vec2(mid_w, rect.h)),
                    ..Default::default()
                },
            );
        }
        draw_texture_ex(
            &image.texture,
            rect.right() - cap_w,
            rect.y,
            WHITE,
            DrawTextureParams {
                source: Some(right_src),
                dest_size: Some(vec2(cap_w, rect.h)),
                ..Default::default()
            },
        );
    } else {
        draw_rectangle(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            if focused {
                Color::from_rgba(255, 244, 224, 255)
            } else {
                Color::from_rgba(245, 232, 208, 255)
            },
        );
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            2.0,
            if focused {
                Color::from_rgba(196, 114, 34, 255)
            } else {
                Color::from_rgba(138, 102, 62, 255)
            },
        );
    }

    let font_ref = ui.legacy_fonts[1]
        .as_ref()
        .map(|(f, _)| f)
        .or(ui.font.as_ref());
    let text_size = 16.0_f32;
    let scale = ui.ui_font_scale(text_size, true);
    let pad_left = 12.0;
    let clear_reserve = if focused && !value.is_empty() {
        32.0
    } else {
        12.0
    };
    let max_text_w = (rect.w - pad_left - clear_reserve).max(20.0);

    let raw_display: std::borrow::Cow<'_, str> = if password {
        std::borrow::Cow::Owned("*".repeat(value.chars().count()))
    } else {
        std::borrow::Cow::Borrowed(value)
    };

    // Trim left characters via slice advance (O(N), zero shifting) like C# `TField.offsetX`.
    let mut visible = raw_display.as_ref();
    while !visible.is_empty()
        && measure_text(visible, font_ref, FONT_RASTER_PX, scale).width > max_text_w
    {
        if let Some(ch) = visible.chars().next() {
            visible = &visible[ch.len_utf8()..];
        } else {
            break;
        }
    }

    let text_y = rect.y + rect.h * 0.5 + text_size * 0.34;
    if value.is_empty() {
        let placeholder_color = if focused {
            Color::from_rgba(132, 86, 44, 220)
        } else {
            Color::from_rgba(148, 124, 96, 215)
        };
        let mut ph = placeholder;
        while !ph.is_empty() && measure_text(ph, font_ref, FONT_RASTER_PX, scale).width > max_text_w
        {
            if let Some((idx, _)) = ph.char_indices().next_back() {
                ph = &ph[..idx];
            } else {
                break;
            }
        }
        draw_text_ex(
            ph,
            (rect.x + pad_left).round(),
            text_y.round(),
            TextParams {
                font: font_ref,
                font_size: FONT_RASTER_PX,
                font_scale: scale,
                color: placeholder_color,
                ..Default::default()
            },
        );
    } else {
        draw_text_ex(
            visible,
            (rect.x + pad_left).round(),
            text_y.round(),
            TextParams {
                font: font_ref,
                font_size: FONT_RASTER_PX,
                font_scale: scale,
                color: Color::from_rgba(44, 24, 10, 255),
                ..Default::default()
            },
        );
    }

    // Blinking C# caret (`rgb(7999781)` = `TField.cs:651`)
    if focused && (tick / 15).is_multiple_of(2) {
        let caret_x = if value.is_empty() {
            rect.x + pad_left
        } else {
            rect.x + pad_left + measure_text(visible, font_ref, FONT_RASTER_PX, scale).width + 1.0
        };
        let caret_h = rect.h * 0.54;
        draw_rectangle(
            caret_x.min(rect.right() - clear_reserve),
            rect.y + (rect.h - caret_h) * 0.5,
            2.0,
            caret_h,
            Color::from_rgba(122, 16, 133, 255),
        );
    }

    // Right-side clear button (`GameCanvas.imgClear`, exact `TField.cs:655-658`)
    let mut cleared = false;
    if focused && !value.is_empty() {
        let clear_rect = Rect::new(
            rect.right() - 28.0,
            rect.y + (rect.h - 22.0) * 0.5,
            22.0,
            22.0,
        );
        let clear_hovered = ui.capture_pointer(clear_rect);
        if let Some(clear_tex) = assets.game_texture("mainImage/myTexture2dclear") {
            draw_texture_ex(
                &clear_tex.texture,
                clear_rect.x,
                clear_rect.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(clear_rect.size()),
                    ..Default::default()
                },
            );
        } else {
            draw_circle(
                clear_rect.center().x,
                clear_rect.center().y,
                9.0,
                if clear_hovered {
                    Color::from_rgba(196, 62, 42, 235)
                } else {
                    Color::from_rgba(162, 112, 68, 210)
                },
            );
            draw_text_ex(
                "x",
                (clear_rect.center().x - 4.0).round(),
                (clear_rect.center().y + 5.0).round(),
                TextParams {
                    font: font_ref,
                    font_size: FONT_RASTER_PX,
                    font_scale: ui.ui_font_scale(13.0, true),
                    color: WHITE,
                    ..Default::default()
                },
            );
        }
        if ui.pointer_tapped(clear_rect) {
            cleared = true;
        }
    }
    cleared
}

/// Draws a native C# glossy golden-orange button (`mainImage/myTexture2dbtnl` / `myTexture2dbtnlf`).
fn draw_csharp_command_btn(
    ui: &UiController,
    assets: &mut AssetStore,
    rect: Rect,
    label: &str,
) -> bool {
    let hovered = ui.capture_pointer(rect);
    let tex_name = if hovered {
        "mainImage/myTexture2dbtnlf"
    } else {
        "mainImage/myTexture2dbtnl"
    };
    if let Some(tex) = assets.game_texture(tex_name) {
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
    } else {
        draw_rectangle(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            if hovered {
                Color::from_rgba(248, 166, 54, 255)
            } else {
                Color::from_rgba(232, 132, 42, 255)
            },
        );
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            2.0,
            Color::from_rgba(88, 42, 14, 255),
        );
    }
    let font_ref = ui.legacy_fonts[1]
        .as_ref()
        .map(|(f, _)| f)
        .or(ui.font.as_ref());
    let size = 16.5_f32;
    let scale = ui.ui_font_scale(size, true);
    let metrics = measure_text(label, font_ref, FONT_RASTER_PX, scale);
    draw_text_ex(
        label,
        (rect.center().x - metrics.width * 0.5).round(),
        (rect.y + rect.h * 0.5 + size * 0.34).round(),
        TextParams {
            font: font_ref,
            font_size: FONT_RASTER_PX,
            font_scale: scale,
            color: Color::from_rgba(62, 28, 8, 255),
            ..Default::default()
        },
    );
    ui.pointer_tapped(rect)
}

fn wrap_client_input_title(ui: &UiController, title: &str, max_width: f32) -> Vec<String> {
    let font_ref = ui.legacy_fonts[1]
        .as_ref()
        .map(|(f, _)| f)
        .or(ui.font.as_ref());
    let scale = ui.ui_font_scale(17.0, true);
    let mut out = Vec::new();
    for para in title.replace('\r', "").split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if measure_text(&candidate, font_ref, FONT_RASTER_PX, scale).width <= max_width {
                line = candidate;
            } else {
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                line = word.to_owned();
            }
        }
        if !line.is_empty() || para.is_empty() {
            out.push(line);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Port of C# `ClientInput.cs` (`cmd -125`):
/// - No full-screen dark backdrop (live game stays visible behind).
/// - Cream 9-slice `PopUp.paintPopUp` positioned in the lower-center.
/// - Centered bold forest-green wrapped title (`mFont.tahoma_7b_green2`).
/// - Native `mainImage/myTexture2dtf` inputs with in-field placeholder (`field.label`),
///   blinking caret, right clear `×` button, Up/Down/Tab focus switching, and Ctrl+V paste.
/// - Native glossy orange `"Đóng"` (left) and `"OK"` (right) buttons BELOW the popup.
/// - Validates non-empty fields with `"Vui lòng nhập đủ thông tin"` (`ClientInput.cs:190-194`).
fn draw_typed_input_modal(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    sw: f32,
    sh: f32,
) {
    let Some(mut form) = state.typed_input.take() else {
        ui.typed_input_focus = None;
        return;
    };
    let interactive = ui.input_enabled.get();
    if interactive && !form.fields.is_empty() {
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if is_key_pressed(KeyCode::Up) || (is_key_pressed(KeyCode::Tab) && shift) {
            form.active_field = if form.active_field == 0 {
                form.fields.len() - 1
            } else {
                form.active_field - 1
            };
        } else if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::Tab) {
            form.active_field = (form.active_field + 1) % form.fields.len();
        }
    }
    let active = form.active_field.min(form.fields.len().saturating_sub(1));
    let w = (sw - 40.0).min(500.0).max(280.0);
    let title_lines = wrap_client_input_title(ui, &form.title, w - 44.0);
    let title_line_h = 26.0;
    let field_h = 44.0;
    let field_step = 54.0;
    let fields_top_offset = 24.0 + title_lines.len() as f32 * title_line_h + 10.0;
    let content_h = fields_top_offset + form.fields.len() as f32 * field_step + 14.0;
    let btn_w = 136.0;
    let btn_h = 42.0;
    let active_numeric = form.fields.get(active).is_some_and(|field| field.kind == 0);
    let kb_reserve = if !cfg!(target_os = "android")
        && state.mod_config.mobile_mode
        && !state.mobile_touch.soft_keyboard_hidden
    {
        if active_numeric { 122.0 } else { 196.0 }
    } else {
        0.0
    };
    let h = content_h.min((sh - kb_reserve - btn_h - 44.0).max(field_h + 16.0));
    let modal_x = (sw - w) * 0.5;
    let modal_y = ((sh - kb_reserve - h - btn_h - 10.0) * 0.5).max(10.0);
    let modal = Rect::new(modal_x, modal_y, w, h);
    let body = Rect::new(modal.x + 6.0, modal.y + 6.0, modal.w - 12.0, modal.h - 12.0);
    let scroll_input = legacy_panels::input(ui, false);
    if ui.typed_input_focus.is_none() {
        ui.typed_input_scroll = panel_layout::ScrollState::default();
    }
    if ui.typed_input_focus != Some(active) || ui.typed_input_height != body.h {
        ui.typed_input_scroll.reveal(
            fields_top_offset - 6.0 + active as f32 * field_step,
            field_h + 6.0,
            body.h,
            content_h,
        );
        ui.typed_input_focus = Some(active);
        ui.typed_input_height = body.h;
    }
    ui.typed_input_scroll.update(body, content_h, false, scroll_input);
    let offset = ui.typed_input_scroll.offset;

    ui.pointer_captured.set(true);
    draw_csharp_popup_frame(ui, modal);

    let font_ref = ui.legacy_fonts[1]
        .as_ref()
        .map(|(f, _)| f)
        .or(ui.font.as_ref());
    let title_scale = ui.ui_font_scale(17.0, true);
    let title_green = Color::from_rgba(25, 118, 32, 255);
    legacy_panels::clip(ui, Some(body));
    for (i, line) in title_lines.iter().enumerate() {
        let tw = measure_text(line, font_ref, FONT_RASTER_PX, title_scale).width;
        draw_text_ex(
            line,
            (modal.center().x - tw * 0.5).round(),
            (modal.y + 34.0 + i as f32 * title_line_h - offset).round(),
            TextParams {
                font: font_ref,
                font_size: FONT_RASTER_PX,
                font_scale: title_scale,
                color: title_green,
                ..Default::default()
            },
        );
    }

    let mut tapped_field = false;
    let ctrl_down = is_key_down(KeyCode::LeftControl)
        || is_key_down(KeyCode::RightControl)
        || is_key_down(KeyCode::LeftSuper)
        || is_key_down(KeyCode::RightSuper);

    for (idx, field) in form.fields.iter_mut().enumerate() {
        let fy = modal.y + fields_top_offset + idx as f32 * field_step - offset;
        let box_rect = Rect::new(modal.x + 18.0, fy, modal.w - 36.0, field_h);
        let focused = idx == active;
        let visible = box_rect.intersect(body);
        // Never let a field hidden by the clipping region receive a click.
        let previous = ui.input_enabled.replace(interactive && body.contains(ui.pointer()));
        let cleared = visible.is_some() && draw_csharp_tfield(
            ui,
            assets,
            box_rect,
            &field.value,
            &field.label,
            focused,
            field.kind == 2,
            state.tick,
        );
        ui.input_enabled.set(previous);
        if cleared && interactive {
            field.value.clear();
        } else if visible.is_some_and(|rect| ui.pointer_tapped(rect)) {
            form.active_field = idx;
            tapped_field = true;
        }
        if focused && interactive {
            if ctrl_down && is_key_pressed(KeyCode::V) {
                if let Some(pasted) = macroquad::miniquad::window::clipboard_get() {
                    for ch in pasted.chars() {
                        if field.value.chars().count() >= 128 {
                            break;
                        }
                        if !ch.is_control() && (field.kind != 0 || ch.is_ascii_digit()) {
                            field.value.push(ch);
                        }
                    }
                }
            }
            while let Some(ch) = get_char_pressed() {
                if ch == crate::text_edit::IME_BACKSPACE_CHAR {
                    field.value.pop();
                } else if !ctrl_down
                    && !ch.is_control()
                    && field.value.chars().count() < 128
                    && (field.kind != 0 || ch.is_ascii_digit())
                {
                    field.value.push(ch);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                field.value.pop();
            }
        }
    }
    legacy_panels::clip(ui, None);
    legacy_panels::scrollbar(ui, body, offset, content_h, 1.0);
    if tapped_field {
        crate::mobile_touch::reopen_os_keyboard(state);
    }

    // Exact C# ClientInput.cs:57-64: "Đóng" on left, "OK" on right, positioned BELOW the popup
    let btn_y = modal.bottom() + 10.0;
    let close_btn = Rect::new(modal.center().x - btn_w - 16.0, btn_y, btn_w, btn_h);
    let ok_btn = Rect::new(modal.center().x + 16.0, btn_y, btn_w, btn_h);
    let close_clicked = draw_csharp_command_btn(ui, assets, close_btn, "Đóng");
    let ok_clicked = draw_csharp_command_btn(ui, assets, ok_btn, "OK");

    let mut soft_submit = false;
    if !cfg!(any(target_os = "android", target_arch = "wasm32"))
        && interactive
        && state.mod_config.mobile_mode
    {
        if let Some(ev) = crate::mobile_touch::draw_soft_keyboard(ui, state, sw, sh, active_numeric)
        {
            if let Some(field) = form.fields.get_mut(active) {
                match ev {
                    crate::mobile_touch::SoftKeyEvent::Char(ch) => {
                        if field.value.chars().count() < 128
                            && (field.kind != 0 || ch.is_ascii_digit())
                        {
                            field.value.push(ch);
                        }
                    }
                    crate::mobile_touch::SoftKeyEvent::Backspace => {
                        field.value.pop();
                    }
                    crate::mobile_touch::SoftKeyEvent::Submit => soft_submit = true,
                    crate::mobile_touch::SoftKeyEvent::Close => {}
                }
            }
        }
    }

    let submit = interactive
        && (ok_clicked
            || soft_submit
            || is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::KpEnter));
    let cancel = interactive && (close_clicked || is_key_pressed(KeyCode::Escape));

    if submit {
        // Exact C# ClientInput.cs:188-195: reject empty fields with "Vui lòng nhập đủ thông tin"
        if form.fields.iter().any(|f| f.value.is_empty()) {
            state.modal_notice = Some("Vui lòng nhập đủ thông tin".to_owned());
            state.typed_input = Some(form);
            return;
        }
        match &form.submit_action {
            crate::state::TypedInputAction::ServerPacket => {
                let values: Vec<String> = form.fields.iter().map(|f| f.value.clone()).collect();
                if let Ok(packet) = crate::protocol::build_typed_input(&values) {
                    net.send(packet);
                }
            }
            crate::state::TypedInputAction::AutoBuyShop {
                purchase_type,
                item_id,
                item_name,
            } => {
                let qty = form
                    .fields
                    .first()
                    .and_then(|f| f.value.trim().parse::<u32>().ok())
                    .unwrap_or(0);
                if qty == 0 || qty > 9999 {
                    state.modal_notice =
                        Some("Vui lòng nhập số lượng từ 1 đến 9999.".to_owned());
                    state.typed_input = Some(form);
                    return;
                }
                crate::auto_items::start_auto_buy(
                    state,
                    *purchase_type,
                    *item_id,
                    item_name.clone(),
                    qty,
                );
            }
            crate::state::TypedInputAction::AutoUpgradeCombine {
                kind,
                target_slot,
                spl_template_id,
                item_name,
            } => {
                let target_stars = form
                    .fields
                    .first()
                    .and_then(|f| f.value.trim().parse::<u8>().ok())
                    .unwrap_or(0);
                if target_stars == 0 || target_stars > 12 {
                    state.modal_notice =
                        Some("Vui lòng nhập số sao mục tiêu từ 1 đến 12.".to_owned());
                    state.typed_input = Some(form);
                    return;
                }
                if crate::advanced_utils::start_auto_upgrade_in_combine(
                    state,
                    *kind,
                    *target_slot,
                    *spl_template_id,
                    target_stars,
                    0,
                ) {
                    state.push_info_toast(format!(
                        "Auto đập {item_name} tới {target_stars}★ (vào menu Bà Hạt Mít)"
                    ));
                }
            }
        }
    } else if !cancel {
        state.typed_input = Some(form);
    }
}

fn draw_active_panel(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    _sw: f32,
    _sh: f32,
) {
    if state.active_panel == ActivePanel::None {
        ui.panel_ui.closed();
        state.item_dialog_open = false;
        return;
    }
    if ui.panel_ui.enter(state.active_panel) {
        state.item_dialog_open = false;
    }
    if legacy_panels::draw(ui, state, assets, net) {
        return;
    }
    let panel = ui.view.panel();
    ui.pointer_captured.set(true);
    let pointer_input = legacy_panels::input(ui, false);
    if ui
        .panel_ui
        .dismiss_outside(panel.contains(pointer_input.pointer), pointer_input)
    {
        state.active_panel = ActivePanel::None;
        ui.panel_ui.closed();
        return;
    }
    ui.capture_pointer(panel);
    ui.panel(panel);
    ui.parchment_text.set(true);

    let close_btn = Rect::new(panel.x + panel.w - 86.0, panel.y + 10.0, 74.0, 28.0);
    if nro_panel_btn(ui, close_btn, "Đóng", NroBtnKind::Red) {
        state.active_panel = ActivePanel::None;
        ui.parchment_text.set(false);
        return;
    }

    match state.active_panel {
        ActivePanel::Xmap => draw_xmap_panel(ui, state, net, panel),
        ActivePanel::ModSettings => draw_mod_panel(ui, state, assets, net, panel),
        ActivePanel::PacketLog => draw_packet_log_panel(ui, state, panel),
        ActivePanel::None
        | ActivePanel::CharacterStats
        | ActivePanel::ZoneList
        | ActivePanel::Shop
        | ActivePanel::MainMenu
        | ActivePanel::Inventory
        | ActivePanel::Equipment
        | ActivePanel::Box
        | ActivePanel::Skills
        | ActivePanel::Quests
        | ActivePanel::Clan
        | ActivePanel::Pet
        | ActivePanel::Trade
        | ActivePanel::Friends
        | ActivePanel::Enemies
        | ActivePanel::CapsuleMap
        | ActivePanel::BossRadar
        | ActivePanel::Achievements
        | ActivePanel::Radar
        | ActivePanel::Combine
        | ActivePanel::CombatFlag
        | ActivePanel::PlayerMenu
        | ActivePanel::LootHistory
        | ActivePanel::WorldChat
        | ActivePanel::NpcMenu => {}
    }
    ui.parchment_text.set(false);
}

fn nro_panel_btn(ui: &UiController, rect: Rect, label: &str, kind: NroBtnKind) -> bool {
    let hovered = ui.capture_pointer(rect);
    let fs = (rect.h * 0.45).clamp(11.0, 14.0);
    ui.draw_nro_game_button(rect, label, fs, kind, hovered);
    ui.pointer_tapped(rect)
}

fn nro_card_box(rect: Rect) {
    draw_rounded_fill(rect, 8.0, Color::from_rgba(166, 114, 58, 225));
    draw_rounded_fill(
        Rect::new(rect.x + 1.2, rect.y + 1.2, (rect.w - 2.4).max(0.0), (rect.h - 2.4).max(0.0)),
        7.0,
        Color::from_rgba(244, 228, 194, 232),
    );
}

fn nro_value_pill(ui: &UiController, rect: Rect, label: &str, text_color: Color) {
    draw_rounded_fill(rect, 7.0, Color::from_rgba(196, 138, 66, 240));
    draw_rounded_fill(
        Rect::new(rect.x + 1.2, rect.y + 1.2, (rect.w - 2.4).max(0.0), (rect.h - 2.4).max(0.0)),
        6.0,
        Color::from_rgba(44, 25, 12, 242),
    );
    let prev = ui.parchment_text.replace(false);
    ui.centered_text(label, rect.center().x, rect.y + rect.h * 0.66, 13, text_color);
    ui.parchment_text.set(prev);
}

fn nro_panel_toggle(ui: &UiController, rect: Rect, label: &str, active: bool) -> bool {
    let hovered = ui.capture_pointer(rect);
    let kind = if active {
        NroBtnKind::Green
    } else {
        NroBtnKind::Wood
    };
    ui.draw_nro_btn_bg(rect, kind, hovered);

    // Crisp right-aligned [BẬT] / [TẮT] badge
    let badge_w = 36.0_f32;
    let badge_h = (rect.h - 10.0).clamp(16.0, 20.0);
    let bx = rect.right() - badge_w - 7.0;
    let by = rect.y + (rect.h - badge_h) * 0.5;
    let badge_rect = Rect::new(bx, by, badge_w, badge_h);
    let (border, bg, ink, txt) = if active {
        (
            Color::from_rgba(30, 74, 20, 255),
            Color::from_rgba(255, 228, 108, 255),
            Color::from_rgba(60, 32, 6, 255),
            "BẬT",
        )
    } else {
        (
            Color::from_rgba(146, 108, 64, 255),
            Color::from_rgba(218, 194, 158, 255),
            Color::from_rgba(104, 68, 32, 255),
            "TẮT",
        )
    };
    draw_rounded_fill(badge_rect, 4.5, border);
    draw_rounded_fill(
        Rect::new(bx + 1.0, by + 1.0, badge_w - 2.0, badge_h - 2.0),
        3.5,
        bg,
    );
    let prev = ui.parchment_text.replace(false);
    ui.centered_text(txt, badge_rect.center().x, by + badge_h * 0.74, 10, ink);

    // Left-aligned auto-shrinking bold label
    let pad_x = 10.0;
    let max_w = (bx - (rect.x + pad_x) - 6.0).max(20.0);
    let font = ui.font_for_hud();
    let mut fs = 13.0_f32;
    while fs > 9.5 {
        let m = measure_text(label, font, FONT_RASTER_PX, ui.ui_font_scale(fs, true));
        if m.width <= max_w {
            break;
        }
        fs -= 0.5;
    }
    let text_color = if active {
        Color::from_rgba(255, 252, 240, 255)
    } else {
        Color::from_rgba(68, 36, 12, 255)
    };
    let text_y = rect.y + (rect.h + fs * 0.68) * 0.5;
    if active {
        ui.draw_txt(
            label,
            rect.x + pad_x + 0.8,
            text_y + 1.0,
            fs.round() as u16,
            Color::from_rgba(22, 54, 18, 210),
        );
    }
    ui.draw_txt(label, rect.x + pad_x, text_y, fs.round() as u16, text_color);
    ui.parchment_text.set(prev);

    ui.pointer_tapped(rect)
}

fn draw_xmap_panel(
    ui: &mut UiController,
    state: &mut GameState,
    net: &mut NetworkSession,
    panel: Rect,
) {
    // Header title + current map pill
    let prev = ui.parchment_text.replace(false);
    ui.draw_txt(
        "XMAP - DỊCH CHUYỂN NHANH",
        panel.x + 18.0,
        panel.y + 29.0,
        17,
        Color::from_rgba(128, 46, 10, 255),
    );
    let cur_name = crate::xmap::map_name_for_id(state, state.map.map_id);
    let badge_text = format!("Map #{}: {cur_name}", state.map.map_id);
    let badge_x = panel.x + 256.0;
    let badge_right_limit = if state.mod_config.xmap_target.is_some() {
        panel.right() - 252.0
    } else {
        panel.right() - 96.0
    };
    if badge_right_limit - badge_x >= 110.0 {
        let badge_rect = Rect::new(badge_x, panel.y + 11.0, badge_right_limit - badge_x, 26.0);
        nro_value_pill(ui, badge_rect, &badge_text, Color::from_rgba(255, 224, 130, 255));
    }
    ui.parchment_text.set(prev);

    if let Some(target_id) = state.mod_config.xmap_target {
        let stop_rect = Rect::new(panel.right() - 244.0, panel.y + 10.0, 150.0, 28.0);
        let label = format!("Hủy Xmap (#{target_id})");
        if nro_panel_btn(ui, stop_rect, &label, NroBtnKind::Red) {
            crate::xmap::finish_xmap(state, Some("Đã hủy Xmap".to_owned()));
        }
    }

    // Quick Waypoints Card
    let wp_card = Rect::new(panel.x + 16.0, panel.y + 44.0, panel.w - 32.0, 62.0);
    nro_card_box(wp_card);
    let prev = ui.parchment_text.replace(false);
    ui.draw_txt(
        "Cổng chuyển nhanh tại bản đồ hiện tại (J: Trái  •  K: Giữa  •  L: Phải)",
        wp_card.x + 12.0,
        wp_card.y + 18.0,
        12,
        Color::from_rgba(136, 58, 14, 255),
    );
    ui.parchment_text.set(prev);

    let waypoints = state.map.waypoints.clone();
    if waypoints.is_empty() {
        let prev = ui.parchment_text.replace(false);
        ui.draw_txt(
            "Bản đồ hiện tại không có cổng chuyển nhanh.",
            wp_card.x + 12.0,
            wp_card.y + 44.0,
            12,
            Color::from_rgba(116, 78, 42, 255),
        );
        ui.parchment_text.set(prev);
    } else {
        let count = waypoints.len().min(4);
        let wp_gap = 8.0;
        let wp_w = ((wp_card.w - 24.0 - wp_gap * (count as f32 - 1.0)) / count as f32)
            .min(185.0)
            .floor();
        for (idx, wp) in waypoints.iter().take(4).enumerate() {
            let r = Rect::new(
                wp_card.x + 12.0 + (idx as f32) * (wp_w + wp_gap),
                wp_card.y + 25.0,
                wp_w,
                30.0,
            );
            if nro_panel_btn(ui, r, &wp.name, NroBtnKind::Orange) {
                let map_w = state.map.pixel_width().max(1);
                let (tx, ty) = crate::xmap::waypoint_teleport_pos(wp, map_w);
                crate::xmap::fast_move_char(state, net, tx, ty);
                crate::map_transition::request(state, net, Some(wp));
                state.active_panel = ActivePanel::None;
                return;
            }
        }
    }

    // 6 Planet / Region Tabs
    let group_count = crate::xmap::XMAP_GROUPS.len();
    let tab_gap = 5.0;
    let tab_w = ((panel.w - 32.0 - tab_gap * (group_count as f32 - 1.0)) / group_count as f32).floor();
    let tab_y = wp_card.bottom() + 8.0;
    for (idx, group) in crate::xmap::XMAP_GROUPS.iter().enumerate() {
        let active = state.mod_config.xmap_group == idx;
        let r = Rect::new(
            panel.x + 16.0 + idx as f32 * (tab_w + tab_gap),
            tab_y,
            tab_w,
            30.0,
        );
        if classic_mod_selector(ui, r, group.name, active) {
            state.mod_config.xmap_group = idx;
        }
    }

    // Map Grid Card
    let grid_card_y = tab_y + 36.0;
    let grid_card = Rect::new(
        panel.x + 16.0,
        grid_card_y,
        panel.w - 32.0,
        (panel.bottom() - grid_card_y - 12.0).max(40.0),
    );
    nro_card_box(grid_card);

    let maps = crate::xmap::maps_for_group(state.mod_config.xmap_group, state.player.gender);
    let cols = if grid_card.w >= 540.0 { 4 } else { 3 };
    let gap = 7.0;
    let btn_w = ((grid_card.w - 20.0 - (cols as f32 - 1.0) * gap) / cols as f32).floor();
    let btn_h = 31.0;
    for (idx, map_id) in maps.iter().copied().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let y = grid_card.y + 10.0 + (row as f32) * (btn_h + 6.0);
        if y + btn_h > grid_card.bottom() - 6.0 {
            break;
        }
        let r = Rect::new(
            grid_card.x + 10.0 + (col as f32) * (btn_w + gap),
            y,
            btn_w,
            btn_h,
        );
        let is_current = state.map.map_id == map_id;
        let is_target = state.mod_config.xmap_target == Some(map_id);
        let kind = if is_target {
            NroBtnKind::Orange
        } else if is_current {
            NroBtnKind::Green
        } else {
            NroBtnKind::Wood
        };
        let name = crate::xmap::map_name_for_id(state, map_id);
        let label = if is_target {
            format!("> {map_id}: {name}")
        } else if is_current {
            format!("* {map_id}: {name}")
        } else {
            format!("{map_id}: {name}")
        };
        if nro_panel_btn(ui, r, &label, kind) {
            crate::xmap::start_xmap(state, net, map_id);
            state.active_panel = ActivePanel::None;
            return;
        }
    }
}

fn classic_mod_selector(ui: &UiController, rect: Rect, label: &str, selected: bool) -> bool {
    let kind = if selected {
        NroBtnKind::Green
    } else {
        NroBtnKind::Wood
    };
    let clicked = nro_panel_btn(ui, rect, label, kind);
    if selected {
        let underline = rect.bottom() - 3.0;
        draw_line(
            rect.x + 10.0,
            underline,
            rect.right() - 10.0,
            underline,
            2.0,
            Color::from_rgba(255, 232, 118, 255),
        );
    }
    clicked
}

fn toggle_auto_discard_from_menu(state: &mut GameState) {
    let enabled = !state.mod_config.auto_discard_non_skh;
    if enabled && state.mod_config.auto_discard_existing_bag {
        state.pending_bag_discard = Some(crate::state::BagDiscardConfirmation::Enable);
    } else {
        crate::auto_items::set_auto_discard_enabled(state, enabled);
    }
}

fn toggle_discard_god_from_menu(state: &mut GameState) {
    let enabled = !state.mod_config.auto_discard_god_items;
    if enabled && state.mod_config.auto_discard_existing_bag {
        state.pending_bag_discard = Some(crate::state::BagDiscardConfirmation::IncludeGod);
    } else {
        crate::auto_items::set_auto_discard_god_items(state, enabled);
        crate::rms::save_mod_prefs(&state.mod_config);
    }
}

fn draw_bag_discard_confirmation(ui: &UiController, state: &mut GameState) {
    use crate::state::BagDiscardConfirmation;
    let Some(action) = state.pending_bag_discard else {
        return;
    };
    if state.active_panel != ActivePanel::ModSettings {
        state.pending_bag_discard = None;
        return;
    }
    let allow_god = state.mod_config.auto_discard_god_items
        || matches!(action, BagDiscardConfirmation::IncludeGod);
    let mut matches = 0;
    let mut spl = 0;
    for item in state.player.inventory.iter().flatten().filter(|item| item.quantity > 0) {
        if crate::auto_items::is_non_skh_discard_candidate(item, state, allow_god) {
            matches += 1;
        } else if crate::auto_items::item_spl_stars(item) > 0 {
            spl += 1;
        }
    }
    let w = ui.view.width.min(470.0) - 20.0;
    let h = if crate::auto_items::ACTIVATION_SET_DISCARD_ENABLED {
        185.0
    } else {
        159.0
    };
    let panel = Rect::new((ui.view.width - w) * 0.5, (ui.view.height - h) * 0.5, w, h);
    ui.pointer_captured.set(true);
    let screen = ui.full_screen_rect();
    draw_rectangle(screen.x, screen.y, screen.w, screen.h, Color::from_rgba(8, 12, 22, 138));
    draw_csharp_popup_frame(ui, panel);
    let previous = ui.parchment_text.replace(true);
    let x = panel.center().x;
    ui.centered_text("Vứt đồ có sẵn trong hành trang?", x, panel.y + 29.0, 19, DARKBROWN);
    ui.centered_text(&format!("{matches} ô trang bị có sẵn khớp bộ lọc."), x, panel.y + 62.0, 16, DARKBROWN);
    ui.centered_text(&format!("Giữ {spl} ô trang bị đã ép SPL."), x, panel.y + 86.0, 16, DARKGREEN);
    if crate::auto_items::ACTIVATION_SET_DISCARD_ENABLED {
        ui.centered_text("Bộ lọc set kích hoạt chỉ áp dụng đồ mới nhặt.", x, panel.y + 112.0, 15, DARKBROWN);
    }
    let button_y = panel.bottom() - 49.0;
    let cancel = Rect::new(x - 150.0, button_y, 142.0, 36.0);
    let confirm = Rect::new(x + 8.0, button_y, 142.0, 36.0);
    if ui.button(cancel, "Hủy", BROWN)
        || (ui.input_enabled.get() && [
            KeyCode::Escape, KeyCode::Enter, KeyCode::KpEnter,
        ].into_iter().any(is_key_pressed))
    {
        state.pending_bag_discard = None;
    } else if ui.button(confirm, "Áp dụng", MAROON) {
        state.pending_bag_discard = None;
        match action {
            BagDiscardConfirmation::Enable => crate::auto_items::set_auto_discard_enabled(state, true),
            BagDiscardConfirmation::ChangeScope => crate::auto_items::set_auto_discard_existing_bag(state, true),
            BagDiscardConfirmation::IncludeGod => crate::auto_items::set_auto_discard_god_items(state, true),
        }
        crate::rms::save_mod_prefs(&state.mod_config);
    }
    ui.parchment_text.set(previous);
}

fn draw_discard_set_picker(ui: &mut UiController, state: &mut GameState, body: Rect) {
    let action_fill = Color::from_rgba(44, 108, 162, 248);
    let header_h = (body.h * 0.12).clamp(20.0, 30.0);
    let back = Rect::new(body.x, body.y, body.w * 0.24, header_h);
    if ui.button(back, "Quay lại", action_fill) {
        ui.panel_ui.mod_discard_set_picker = false;
        return;
    }
    let caption = if !state.mod_config.auto_discard_non_skh {
        "Tự vứt đang tắt"
    } else if state.mod_config.auto_discard_existing_bag {
        "Đồ không kích hoạt: gồm cả hành trang"
    } else {
        "Đồ không kích hoạt: chỉ từ lúc nhặt"
    };
    ui.draw_nro_btn_label(
        Rect::new(back.right(), body.y, body.w - back.w, header_h),
        caption,
        14.0,
        !state.mod_config.classic_menu,
    );

    let sets = crate::auto_items::DISCARD_ACTIVATION_SETS;
    let columns = if body.h >= 200.0 { 3 } else { 4 };
    let info = Rect::new(body.x, body.y + header_h + 2.0, body.w, header_h);
    ui.draw_nro_btn_label(info, "Set đã chọn: chỉ đồ mới nhặt · Giữ đồ đã ép SPL", 13.0, !state.mod_config.classic_menu);
    let rows = sets.len().div_ceil(columns);
    let gap = 4.0;
    let width = (body.w - gap * (columns - 1) as f32) / columns as f32;
    let height = ((body.bottom() - info.bottom() - gap * rows as f32) / rows as f32).min(29.0);
    for (index, (ids, fallback)) in sets.iter().enumerate() {
        let id = ids[0];
        let name = state
            .item_option_templates
            .iter()
            .find(|option| option.id == id)
            .and_then(|option| option.name.trim().strip_prefix("Set "))
            .filter(|name| !name.is_empty())
            .unwrap_or(fallback);
        let selected = state.mod_config.auto_discard_sets.contains(&id);
        let (label, fill) = if selected {
            (format!("Vứt · {name}"), Color::from_rgba(182, 54, 42, 250))
        } else {
            (name.to_owned(), action_fill)
        };
        let cell = Rect::new(
            body.x + (index % columns) as f32 * (width + gap),
            info.bottom() + gap + (index / columns) as f32 * (height + gap),
            width,
            height,
        );
        if ui.button(cell, &label, fill) {
            crate::auto_items::toggle_auto_discard_set(state, id);
            crate::rms::save_mod_prefs(&state.mod_config);
        }
    }
}

#[allow(clippy::too_many_lines)]
fn draw_mod_panel(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    panel: Rect,
) {
    let modern_hdr_btn = Rect::new(panel.x + 216.0, panel.y + 10.0, 98.0, 28.0);
    let classic_hdr_btn = Rect::new(panel.x + 318.0, panel.y + 10.0, 98.0, 28.0);
    let title = "TRUNG TÂM MOD (F6)";
    let title_x = panel.x + 18.0;
    let mut title_size = 17;
    while title_size > 10
        && measure_text(
            title,
            ui.font.as_ref(),
            FONT_RASTER_PX,
            ui.ui_font_scale(f32::from(title_size), false),
        )
        .width
            > modern_hdr_btn.x - title_x - 8.0
    {
        title_size -= 1;
    }
    let prev = ui.parchment_text.replace(false);
    ui.draw_txt(
        title,
        title_x,
        panel.y + 28.0,
        title_size,
        Color::from_rgba(128, 46, 10, 255),
    );
    ui.parchment_text.set(prev);

    if classic_mod_selector(
        ui,
        modern_hdr_btn,
        "Menu: Đời mới",
        !state.mod_config.classic_menu,
    ) && state.mod_config.classic_menu
    {
        state.mod_config.classic_menu = false;
        crate::rms::save_mod_prefs(&state.mod_config);
        ui.panel_ui.suppress_outside_click();
        state.push_info_toast("Đã chuyển sang menu đời mới".to_owned());
        return;
    }
    if classic_mod_selector(
        ui,
        classic_hdr_btn,
        "Menu: Đời cũ",
        state.mod_config.classic_menu,
    ) && !state.mod_config.classic_menu
    {
        state.mod_config.classic_menu = true;
        crate::rms::save_mod_prefs(&state.mod_config);
        ui.panel_ui.suppress_outside_click();
        state.push_info_toast("Đã chuyển sang Menu Đời Cũ (Cổ điển)".to_owned());
        return;
    }

    // Emergency "Stop all auto" button right next to Close button
    let stop_all_btn = Rect::new(panel.right() - 210.0, panel.y + 10.0, 118.0, 28.0);
    let any_auto = state.mod_config.any_auto_active() || state.auto_stat.is_some();
    let stop_kind = if any_auto {
        NroBtnKind::Red
    } else {
        NroBtnKind::Wood
    };
    if nro_panel_btn(ui, stop_all_btn, "Tắt hết Auto", stop_kind) {
        state.mod_config.auto_attack = false;
        state.mod_config.auto_ak = false;
        state.auto_stat = None;
        state.mod_config.auto_pick = false;
        state.mod_config.auto_revive = false;
        state.mod_config.auto_revive_mode = 0;
        state.mod_config.auto_dodge_boss = false;
        state.mod_config.lock_position = false;
        state.mod_config.auto_goback = false;
        state.mod_config.auto_empty_zone = false;
        state.mod_config.auto_harvest_beans = false;
        state.mod_config.auto_donate_beans = false;
        state.mod_config.auto_attack_on_pet_call = false;
        state.mod_config.auto_store_vip_to_box = false;
        state.mod_config.auto_sell_trash_under_4star = false;
        state.mod_config.bo_mong.enabled = false;
        state.mod_config.boss_hunt.scan_task = None;
        state.mod_config.boss_hunt.auto_focus_boss = false;
        state.mod_config.boss_hunt.auto_stick_boss = false;
        state.mod_config.boss_hunt.auto_combo_mode = 0;
        crate::advanced_utils::stop_all_advanced_utils(state);
        crate::fleet_automation::stop_auto_trade_and_sell(state);
        if state.mod_config.xmap_target.is_some() {
            crate::xmap::finish_xmap(state, None);
        }
        crate::auto_items::clear_all_auto_items(state);
        state.push_info_toast("Đã tắt toàn bộ chế độ Auto!".to_owned());
    }

    // 5 clean category tabs
    let tab_labels = ["Tự Động", "Vật Phẩm", "Map & Boss", "Hiệu Năng", "Giao Diện"];
    let tab_gap = 6.0;
    let tab_w = ((panel.w - 40.0 - tab_gap * 4.0) / 5.0).floor();
    let tab_y = panel.y + 44.0;
    for (idx, label) in tab_labels.iter().enumerate() {
        let r = Rect::new(
            panel.x + 20.0 + idx as f32 * (tab_w + tab_gap),
            tab_y,
            tab_w,
            30.0,
        );
        if classic_mod_selector(ui, r, label, state.mod_config.mod_tab.min(4) == idx) {
            state.mod_config.mod_tab = idx;
        }
    }

    let body_card = Rect::new(
        panel.x + 16.0,
        tab_y + 36.0,
        panel.w - 32.0,
        (panel.bottom() - (tab_y + 36.0) - 10.0).max(60.0),
    );
    nro_card_box(body_card);
    let body_y = body_card.y + 8.0;
    let body_x = body_card.x + 8.0;
    let body_w = body_card.w - 16.0;
    let col_w = ((body_w - 8.0) * 0.5).floor();
    let mut prefs_dirty = false;

    match state.mod_config.mod_tab {
        // Tab 0: Quick Profiles + Auto Combat / Pick / Revive / Dodge Boss / Reconnect / Beans
        0 => {
            let prof_w = ((body_w - 16.0) / 3.0).floor();
            if nro_panel_btn(
                ui,
                Rect::new(body_x, body_y, prof_w, 28.0),
                "Treo Farm",
                NroBtnKind::Orange,
            ) {
                state.mod_config.apply_profile_farm();
                prefs_dirty = true;
                state.push_info_toast("Đã bật Profile: Treo Đệ / Farm".to_owned());
            }
            if nro_panel_btn(
                ui,
                Rect::new(body_x + prof_w + 8.0, body_y, prof_w, 28.0),
                "Săn Boss",
                NroBtnKind::Orange,
            ) {
                state.mod_config.apply_profile_boss();
                prefs_dirty = true;
                state.push_info_toast("Đã bật Profile: Săn Boss".to_owned());
            }
            if nro_panel_btn(
                ui,
                Rect::new(body_x + (prof_w + 8.0) * 2.0, body_y, prof_w, 28.0),
                "Siêu Nhẹ FPS",
                NroBtnKind::Orange,
            ) {
                state.mod_config.apply_profile_max_fps();
                prefs_dirty = true;
                state.push_info_toast("Đã bật Profile: Siêu Nhẹ / Max FPS".to_owned());
            }

            let revive_label = match state.mod_config.auto_revive_mode {
                1 => "Auto Hồi sinh: Về nhà",
                2 => "Auto Hồi sinh: Dùng ngọc",
                _ if state.mod_config.auto_revive => "Auto Hồi sinh: Dùng ngọc",
                _ => "Auto Hồi sinh: TẮT",
            };
            let revive_on = state.mod_config.auto_revive || state.mod_config.auto_revive_mode > 0;
            let items: [(bool, &str, u8); 10] = [
                (state.mod_config.auto_attack, "Tàn sát quái (T | ts)", 0),
                (
                    state.mod_config.dich_chuyen_pem,
                    "Dịch chuyển khi tàn sát (dc)",
                    1,
                ),
                (state.mod_config.auto_ak, "Tự động đánh tại chỗ (A)", 2),
                (
                    state.mod_config.auto_skill_rotation,
                    "Auto xoay vòng chiêu",
                    3,
                ),
                (state.mod_config.auto_pick, "Auto nhặt vật phẩm (N)", 4),
                (state.mod_config.pick_only_mine, "Chỉ nhặt đồ của mình", 5),
                (revive_on, revive_label, 6),
                (state.mod_config.auto_dodge_boss, "Auto đổi khu né Boss", 7),
                (
                    state.mod_config.avoid_super_mob,
                    "Né siêu quái khi tàn sát",
                    8,
                ),
                (
                    state.mod_config.auto_reconnect,
                    "Tự kết nối lại khi rớt mạng",
                    9,
                ),
            ];
            let grid_y = body_y + 34.0;
            for (idx, (val, label, code)) in items.iter().enumerate() {
                let col = idx % 2;
                let row = idx / 2;
                let r = Rect::new(
                    body_x + col as f32 * (col_w + 8.0),
                    grid_y + row as f32 * 33.0,
                    col_w,
                    29.0,
                );
                let clicked = if *code == 6 {
                    nro_panel_btn(
                        ui,
                        r,
                        label,
                        if *val { NroBtnKind::Green } else { NroBtnKind::Wood },
                    )
                } else {
                    nro_panel_toggle(ui, r, label, *val)
                };
                if clicked {
                    match code {
                        0 => state.mod_config.auto_attack = !state.mod_config.auto_attack,
                        1 => {
                            state.mod_config.dich_chuyen_pem = !state.mod_config.dich_chuyen_pem;
                            prefs_dirty = true;
                        }
                        2 => state.mod_config.auto_ak = !state.mod_config.auto_ak,
                        3 => {
                            state.mod_config.auto_skill_rotation =
                                !state.mod_config.auto_skill_rotation;
                            prefs_dirty = true;
                        }
                        4 => state.mod_config.auto_pick = !state.mod_config.auto_pick,
                        5 => {
                            state.mod_config.pick_only_mine = !state.mod_config.pick_only_mine;
                            prefs_dirty = true;
                        }
                        6 => {
                            state.mod_config.auto_revive_mode =
                                (state.mod_config.auto_revive_mode + 1) % 3;
                            state.mod_config.auto_revive = state.mod_config.auto_revive_mode > 0;
                            prefs_dirty = true;
                        }
                        7 => {
                            state.mod_config.auto_dodge_boss = !state.mod_config.auto_dodge_boss;
                            prefs_dirty = true;
                        }
                        8 => {
                            state.mod_config.avoid_super_mob = !state.mod_config.avoid_super_mob;
                            prefs_dirty = true;
                        }
                        _ => {
                            state.mod_config.auto_reconnect = !state.mod_config.auto_reconnect;
                            prefs_dirty = true;
                        }
                    }
                }
            }

            // Interactive Auto Bean HP% & KI% steppers
            let step_y = grid_y + 168.0;
            let step_btn_w = 46.0;
            let label_w = (col_w - step_btn_w * 2.0 - 12.0).max(90.0);

            let hp_x = body_x;
            if nro_panel_btn(ui, Rect::new(hp_x, step_y, step_btn_w, 28.0), "-5%", NroBtnKind::Wood) {
                state.mod_config.auto_bean_hp_percent =
                    state.mod_config.auto_bean_hp_percent.saturating_sub(5);
                prefs_dirty = true;
            }
            let hp_box = Rect::new(hp_x + step_btn_w + 6.0, step_y, label_w, 28.0);
            nro_value_pill(
                ui,
                hp_box,
                &format!("Đậu HP <= {}%", state.mod_config.auto_bean_hp_percent),
                Color::from_rgba(255, 145, 130, 255),
            );
            if nro_panel_btn(
                ui,
                Rect::new(hp_box.right() + 6.0, step_y, step_btn_w, 28.0),
                "+5%",
                NroBtnKind::Green,
            ) {
                state.mod_config.auto_bean_hp_percent =
                    (state.mod_config.auto_bean_hp_percent + 5).min(95);
                prefs_dirty = true;
            }

            let mp_x = body_x + col_w + 8.0;
            if nro_panel_btn(ui, Rect::new(mp_x, step_y, step_btn_w, 28.0), "-5%", NroBtnKind::Wood) {
                state.mod_config.auto_bean_mp_percent =
                    state.mod_config.auto_bean_mp_percent.saturating_sub(5);
                prefs_dirty = true;
            }
            let mp_box = Rect::new(mp_x + step_btn_w + 6.0, step_y, label_w, 28.0);
            nro_value_pill(
                ui,
                mp_box,
                &format!("Đậu KI <= {}%", state.mod_config.auto_bean_mp_percent),
                Color::from_rgba(125, 210, 255, 255),
            );
            if nro_panel_btn(
                ui,
                Rect::new(mp_box.right() + 6.0, step_y, step_btn_w, 28.0),
                "+5%",
                NroBtnKind::Green,
            ) {
                state.mod_config.auto_bean_mp_percent =
                    (state.mod_config.auto_bean_mp_percent + 5).min(95);
                prefs_dirty = true;
            }
        }

        // Tab 1: Auto Discard Non-SKH Equipment & Active Auto Timed Use / Auto Open
        1 => {
            let can_discard_sets = crate::auto_items::ACTIVATION_SET_DISCARD_ENABLED;
            if can_discard_sets && ui.panel_ui.mod_discard_set_picker {
                draw_discard_set_picker(
                    ui,
                    state,
                    Rect::new(
                        panel.x + 20.0,
                        body_y,
                        panel.w - 40.0,
                        panel.bottom() - body_y - 14.0,
                    ),
                );
                return;
            }
            let mut y = body_y;
            if nro_panel_toggle(
                ui,
                Rect::new(body_x, y, if can_discard_sets { col_w } else { body_w }, 32.0),
                "Tự vứt đồ không kích hoạt (vutdo)",
                state.mod_config.auto_discard_non_skh,
            ) {
                toggle_auto_discard_from_menu(state);
            }
            if can_discard_sets && nro_panel_btn(
                ui,
                Rect::new(body_x + col_w + 8.0, y, col_w, 32.0),
                &format!("Lọc set kích hoạt ({})", state.mod_config.auto_discard_sets.len()),
                NroBtnKind::Orange,
            ) {
                ui.panel_ui.mod_discard_set_picker = true;
                return;
            }
            y += 38.0;

            if state.mod_config.auto_discard_non_skh {
                if nro_panel_toggle(
                    ui,
                    Rect::new(body_x, y, body_w, 30.0),
                    "Có vứt Đồ Thần Linh không KH (vutdtl)",
                    state.mod_config.auto_discard_god_items,
                ) {
                    toggle_discard_god_from_menu(state);
                }
                y += 36.0;

                let pickup_only = !state.mod_config.auto_discard_existing_bag;
                if nro_panel_btn(
                    ui,
                    Rect::new(body_x, y, col_w, 30.0),
                    "Chỉ tính lúc bắt đầu nhặt",
                    if pickup_only { NroBtnKind::Green } else { NroBtnKind::Wood },
                ) && !pickup_only
                {
                    crate::auto_items::set_auto_discard_existing_bag(state, false);
                    prefs_dirty = true;
                }
                if nro_panel_btn(
                    ui,
                    Rect::new(body_x + col_w + 8.0, y, col_w, 30.0),
                    "Vứt ngay trong hành trang",
                    if !pickup_only { NroBtnKind::Red } else { NroBtnKind::Wood },
                ) && pickup_only
                {
                    state.pending_bag_discard = Some(crate::state::BagDiscardConfirmation::ChangeScope);
                }
                y += 36.0;
            } else {
                ui.draw_txt(
                    "Bật để chọn vứt Đồ Thần Linh và chế độ vứt ngay túi / chỉ từ lúc nhặt.",
                    body_x,
                    y + 14.0,
                    13,
                    Color::from_rgba(116, 72, 34, 255),
                );
                y += 28.0;
            }

            let active_timed = state.mod_config.auto_timed_uses.len();
            let active_open = state.mod_config.auto_open_items.len();
            ui.draw_txt(
                &format!("Auto Sử Dụng ({active_timed}) & Auto Mở ({active_open}):"),
                body_x,
                y + 16.0,
                13,
                Color::from_rgba(128, 46, 10, 255),
            );
            y += 24.0;

            if active_timed == 0 && active_open == 0 {
                ui.draw_txt(
                    "• Ấn vào vật phẩm thời gian (Cuồng nộ, Bổ huyết...) trong Túi → chọn Auto sử dụng.",
                    body_x,
                    y + 14.0,
                    13,
                    Color::from_rgba(78, 46, 20, 255),
                );
                ui.draw_txt(
                    "• Ấn vào CSKB / hộp quà trong Túi → chọn Auto mở để mở liên tục tới khi tắt.",
                    body_x,
                    y + 34.0,
                    13,
                    Color::from_rgba(78, 46, 20, 255),
                );
            } else {
                let now = crate::clock::Instant::now();
                let mut remove_timed: Option<i16> = None;
                let mut remove_open: Option<i16> = None;
                for entry in &state.mod_config.auto_timed_uses {
                    if y + 28.0 > body_card.bottom() - 38.0 {
                        break;
                    }
                    let rem = entry.next_use_at.saturating_duration_since(now).as_secs();
                    let name = crate::auto_items::item_display_name(state, entry.template_id);
                    ui.draw_txt(
                        &format!(
                            "[Auto SD] {name} — tiếp sau {}",
                            crate::auto_items::format_duration_short(rem)
                        ),
                        body_x + 4.0,
                        y + 18.0,
                        13,
                        Color::from_rgba(24, 108, 42, 255),
                    );
                    if nro_panel_btn(
                        ui,
                        Rect::new(body_card.right() - 78.0, y, 68.0, 24.0),
                        "Tắt",
                        NroBtnKind::Red,
                    ) {
                        remove_timed = Some(entry.template_id);
                    }
                    y += 28.0;
                }
                for entry in &state.mod_config.auto_open_items {
                    if y + 28.0 > body_card.bottom() - 38.0 {
                        break;
                    }
                    let name = crate::auto_items::item_display_name(state, entry.template_id);
                    let qty = crate::auto_items::bag_item_total_qty(state, entry.template_id);
                    ui.draw_txt(
                        &format!("[Auto Mở] {name} (còn x{qty})"),
                        body_x + 4.0,
                        y + 18.0,
                        13,
                        Color::from_rgba(148, 72, 12, 255),
                    );
                    if nro_panel_btn(
                        ui,
                        Rect::new(body_card.right() - 78.0, y, 68.0, 24.0),
                        "Tắt",
                        NroBtnKind::Red,
                    ) {
                        remove_open = Some(entry.template_id);
                    }
                    y += 28.0;
                }
                if let Some(tid) = remove_timed {
                    state
                        .mod_config
                        .auto_timed_uses
                        .retain(|entry| entry.template_id != tid);
                    state.push_info_toast(format!(
                        "Đã tắt Auto sử dụng: {}",
                        crate::auto_items::item_display_name(state, tid)
                    ));
                }
                if let Some(tid) = remove_open {
                    state
                        .mod_config
                        .auto_open_items
                        .retain(|entry| entry.template_id != tid);
                    state.push_info_toast(format!(
                        "Đã tắt Auto mở: {}",
                        crate::auto_items::item_display_name(state, tid)
                    ));
                }
                if nro_panel_btn(
                    ui,
                    Rect::new(body_x, body_card.bottom() - 36.0, body_w, 28.0),
                    "Tắt tất cả Auto Sử Dụng & Auto Mở",
                    NroBtnKind::Red,
                ) {
                    state.mod_config.auto_timed_uses.clear();
                    state.mod_config.auto_open_items.clear();
                    state.push_info_toast("Đã tắt toàn bộ Auto sử dụng & Auto mở!".to_owned());
                }
            }
        }

        // Tab 2: Map Navigation, Xmap & Boss Tools
        2 => {
            let third_w = ((body_w - 16.0) / 3.0).floor();
            if nro_panel_btn(
                ui,
                Rect::new(body_x, body_y, third_w, 32.0),
                "Mở bảng Xmap (X)",
                NroBtnKind::Orange,
            ) {
                state.active_panel = ActivePanel::Xmap;
                return;
            }
            if nro_panel_btn(
                ui,
                Rect::new(body_x + third_w + 8.0, body_y, third_w, 32.0),
                "Đổi Khu vực",
                NroBtnKind::Orange,
            ) {
                toggle_panel(state, net, ActivePanel::ZoneList);
                return;
            }
            let xmap_cancel_label = state.mod_config.xmap_target.map_or_else(
                || "Xmap: Đang nghỉ".to_owned(),
                |id| format!("Hủy Xmap (#{id})"),
            );
            let xmap_cancel_kind = if state.mod_config.xmap_target.is_some() {
                NroBtnKind::Red
            } else {
                NroBtnKind::Wood
            };
            if nro_panel_btn(
                ui,
                Rect::new(body_x + (third_w + 8.0) * 2.0, body_y, third_w, 32.0),
                &xmap_cancel_label,
                xmap_cancel_kind,
            ) && state.mod_config.xmap_target.is_some()
            {
                crate::xmap::finish_xmap(state, Some("Đã hủy Xmap".to_owned()));
            }

            let wp_y = body_y + 40.0;
            for (idx, (label, dir)) in [
                ("Chuyển Map Trái (J)", 0_u8),
                ("Chuyển Map Giữa (K)", 2_u8),
                ("Chuyển Map Phải (L)", 1_u8),
            ]
            .iter()
            .enumerate()
            {
                let r = Rect::new(body_x + idx as f32 * (third_w + 8.0), wp_y, third_w, 30.0);
                if nro_panel_btn(ui, r, label, NroBtnKind::Wood) {
                    state.active_panel = ActivePanel::None;
                    crate::xmap::load_map(state, net, *dir);
                    return;
                }
            }

            let lock_caption = if state.mod_config.lock_position {
                format!(
                    "Khóa vị trí ({}, {})",
                    state.mod_config.lock_x, state.mod_config.lock_y
                )
            } else {
                "Khóa vị trí hiện tại (kv)".to_owned()
            };
            let boss_toggles = [
                (state.mod_config.show_boss_line, "Kẻ đường dẫn tới Boss (kb)".to_owned(), 0_u8),
                (state.mod_config.show_boss_notify, "Thông báo Boss góc phải (tbb)".to_owned(), 2),
                (state.mod_config.show_zone_chars, "Danh sách người & Boss khu".to_owned(), 3),
                (state.mod_config.lock_position, lock_caption, 4),
                (state.mod_config.pick_mob.vuot_dia_hinh, "Tàn sát vượt địa hình (vdh)".to_owned(), 5),
                (state.mod_config.cross_terrain, "Xuyên tường (xt)".to_owned(), 6),
            ];
            let toggle_y = wp_y + 38.0;
            for (idx, (val, caption, code)) in boss_toggles.iter().enumerate() {
                let col = idx % 2;
                let row = idx / 2;
                let r = Rect::new(
                    body_x + col as f32 * (col_w + 8.0),
                    toggle_y + row as f32 * 38.0,
                    col_w,
                    32.0,
                );
                if nro_panel_toggle(ui, r, caption, *val) {
                    match code {
                        0 => {
                            state.mod_config.show_boss_line = !state.mod_config.show_boss_line;
                            prefs_dirty = true;
                        }
                        2 => {
                            state.mod_config.show_boss_notify = !state.mod_config.show_boss_notify;
                            prefs_dirty = true;
                        }
                        3 => {
                            state.mod_config.show_zone_chars = !state.mod_config.show_zone_chars;
                            prefs_dirty = true;
                        }
                        4 => {
                            state.mod_config.lock_position = !state.mod_config.lock_position;
                            if state.mod_config.lock_position {
                                state.mod_config.lock_x = state.player.x;
                                state.mod_config.lock_y = state.player.y;
                                state.push_info_toast(format!(
                                    "Đã khóa vị trí tại ({}, {})",
                                    state.player.x, state.player.y
                                ));
                            } else {
                                state.push_info_toast("Đã tắt khóa vị trí".to_owned());
                            }
                        }
                        5 => {
                            state.mod_config.pick_mob.vuot_dia_hinh =
                                !state.mod_config.pick_mob.vuot_dia_hinh;
                            prefs_dirty = true;
                        }
                        _ => {
                            state.mod_config.cross_terrain = !state.mod_config.cross_terrain;
                            prefs_dirty = true;
                        }
                    }
                }
            }
        }

        // Tab 3: Performance, Speed, Combat VFX, BGM/SFX Volume & Texture RAM Cache
        3 => {
            ui.draw_txt(
                &format!(
                    "Tốc độ game: {:.1}x  (Chat: spd1..spd4)",
                    state.mod_config.game_speed
                ),
                body_x,
                body_y + 12.0,
                13,
                Color::from_rgba(128, 46, 10, 255),
            );
            let speeds = [1.0_f32, 1.5, 2.0, 3.0, 4.0];
            let spd_w = ((body_w - 32.0) / 5.0).floor();
            for (idx, &speed) in speeds.iter().enumerate() {
                let r = Rect::new(
                    body_x + idx as f32 * (spd_w + 8.0),
                    body_y + 19.0,
                    spd_w,
                    28.0,
                );
                let active = (state.mod_config.game_speed - speed).abs() < 0.05;
                if nro_panel_btn(
                    ui,
                    r,
                    &format!("{speed:.1}x"),
                    if active { NroBtnKind::Green } else { NroBtnKind::Wood },
                ) {
                    state.mod_config.game_speed = speed;
                    state.push_info_toast(format!("Tốc độ game: {speed:.1}x"));
                }
            }

            let perf_toggles = [
                (
                    state.mod_config.enhanced_combat_fx,
                    "Hiệu ứng đánh nâng cao (Chém + Beam)",
                    0_u8,
                ),
                (
                    state.mod_config.reduce_effects,
                    "Giảm hiệu ứng nặng (giamfx)",
                    1,
                ),
                (
                    state.mod_config.hide_background,
                    "Xóa nền tăng FPS tối đa (xoanen)",
                    2,
                ),
                (
                    state.mod_config.hide_other_players,
                    "Ẩn người chơi khác (anng)",
                    3,
                ),
                (assets.low_graphics, "Đồ họa thấp (Low Graphics)", 4),
                (state.mod_config.show_fps, "Hiện FPS & Ping ms (fps)", 5),
            ];
            let grid_y = body_y + 54.0;
            for (idx, (val, label, code)) in perf_toggles.iter().enumerate() {
                let col = idx % 2;
                let row = idx / 2;
                let r = Rect::new(
                    body_x + col as f32 * (col_w + 8.0),
                    grid_y + row as f32 * 35.0,
                    col_w,
                    31.0,
                );
                if nro_panel_toggle(ui, r, label, *val) {
                    match code {
                        0 => {
                            state.mod_config.enhanced_combat_fx =
                                !state.mod_config.enhanced_combat_fx;
                            prefs_dirty = true;
                        }
                        1 => {
                            state.mod_config.reduce_effects = !state.mod_config.reduce_effects;
                            prefs_dirty = true;
                        }
                        2 => {
                            state.mod_config.hide_background = !state.mod_config.hide_background;
                            prefs_dirty = true;
                        }
                        3 => {
                            state.mod_config.hide_other_players =
                                !state.mod_config.hide_other_players;
                            prefs_dirty = true;
                        }
                        4 => {
                            assets.low_graphics = !assets.low_graphics;
                            crate::rms::save_low_graphics(assets.low_graphics);
                            state.push_info_toast(format!(
                                "Đồ họa thấp: {}",
                                if assets.low_graphics {
                                    "[Bật]"
                                } else {
                                    "[Tắt]"
                                }
                            ));
                        }
                        _ => {
                            state.mod_config.show_fps = !state.mod_config.show_fps;
                            prefs_dirty = true;
                        }
                    }
                }
            }

            // Independent BGM & SFX Volume Steppers
            let vol_y = grid_y + 110.0;
            let step_btn_w = 46.0;
            let label_w = (col_w - step_btn_w * 2.0 - 12.0).max(90.0);
            let bgm_x = body_x;
            if nro_panel_btn(ui, Rect::new(bgm_x, vol_y, step_btn_w, 28.0), "-10%", NroBtnKind::Wood) {
                state.mod_config.bgm_volume = state.mod_config.bgm_volume.saturating_sub(10);
                state
                    .sound
                    .set_volumes(state.mod_config.bgm_volume, state.mod_config.sfx_volume);
                prefs_dirty = true;
            }
            let bgm_box = Rect::new(bgm_x + step_btn_w + 6.0, vol_y, label_w, 28.0);
            nro_value_pill(
                ui,
                bgm_box,
                &format!("Nhạc nền: {}%", state.mod_config.bgm_volume),
                Color::from_rgba(175, 225, 255, 255),
            );
            if nro_panel_btn(
                ui,
                Rect::new(bgm_box.right() + 6.0, vol_y, step_btn_w, 28.0),
                "+10%",
                NroBtnKind::Green,
            ) {
                state.mod_config.bgm_volume = (state.mod_config.bgm_volume + 10).min(100);
                state
                    .sound
                    .set_volumes(state.mod_config.bgm_volume, state.mod_config.sfx_volume);
                prefs_dirty = true;
            }

            let sfx_x = body_x + col_w + 8.0;
            if nro_panel_btn(ui, Rect::new(sfx_x, vol_y, step_btn_w, 28.0), "-10%", NroBtnKind::Wood) {
                state.mod_config.sfx_volume = state.mod_config.sfx_volume.saturating_sub(10);
                state
                    .sound
                    .set_volumes(state.mod_config.bgm_volume, state.mod_config.sfx_volume);
                prefs_dirty = true;
            }
            let sfx_box = Rect::new(sfx_x + step_btn_w + 6.0, vol_y, label_w, 28.0);
            nro_value_pill(
                ui,
                sfx_box,
                &format!("Hiệu ứng: {}%", state.mod_config.sfx_volume),
                Color::from_rgba(255, 225, 145, 255),
            );
            if nro_panel_btn(
                ui,
                Rect::new(sfx_box.right() + 6.0, vol_y, step_btn_w, 28.0),
                "+10%",
                NroBtnKind::Green,
            ) {
                state.mod_config.sfx_volume = (state.mod_config.sfx_volume + 10).min(100);
                state
                    .sound
                    .set_volumes(state.mod_config.bgm_volume, state.mod_config.sfx_volume);
                prefs_dirty = true;
            }

            // Live GPU Texture Cache Diagnostics + Manual LRU Trim button
            let cache_y = vol_y + 34.0;
            let (n_icons, n_bg, n_tiles, n_mobs, n_async) = assets.cache_counts();
            let cache_w = body_w - 134.0;
            nro_value_pill(
                ui,
                Rect::new(body_x, cache_y, cache_w, 28.0),
                &format!("GPU Cache: {n_icons} icon | {n_tiles} tile | {n_bg} bg | {n_mobs} quái | chờ: {n_async}"),
                Color::from_rgba(190, 235, 205, 255),
            );
            if nro_panel_btn(
                ui,
                Rect::new(body_x + cache_w + 8.0, cache_y, 126.0, 28.0),
                "Dọn Cache RAM",
                NroBtnKind::Orange,
            ) {
                let freed = assets.evict_lru_textures();
                state.push_info_toast(format!("Đã giải phóng {freed} texture cũ khỏi RAM"));
            }
        }

        // Tab 4: UI Preferences, Live Farm Session Stats & Shortcut Cheat Sheet
        _ => {
            let ui_toggles = [
                (
                    state.mod_config.grid_inventory,
                    if state.mod_config.grid_inventory {
                        "Hành trang: Dạng lưới"
                    } else {
                        "Hành trang: Dạng danh sách"
                    },
                    0_u8,
                ),
                (
                    state.mod_config.mobile_mode,
                    if state.mod_config.mobile_mode {
                        "Giao diện: Mobile (Cảm ứng)"
                    } else {
                        "Giao diện: PC (Phím + Chuột)"
                    },
                    1,
                ),
                (state.mod_config.show_world_chat, "Hiện Chat Thế Giới", 2),
                (state.mod_config.show_farm_hud, "Thống kê Farm trên HUD", 3),
            ];
            for (idx, (val, caption, code)) in ui_toggles.iter().enumerate() {
                let col = idx % 2;
                let row = idx / 2;
                let r = Rect::new(
                    body_x + col as f32 * (col_w + 8.0),
                    body_y + row as f32 * 35.0,
                    col_w,
                    31.0,
                );
                let clicked = if *code <= 1 {
                    nro_panel_btn(
                        ui,
                        r,
                        caption,
                        if *val { NroBtnKind::Green } else { NroBtnKind::Wood },
                    )
                } else {
                    nro_panel_toggle(ui, r, caption, *val)
                };
                if clicked {
                    match code {
                        0 => {
                            state.mod_config.grid_inventory = !state.mod_config.grid_inventory;
                            prefs_dirty = true;
                        }
                        1 => {
                            state.mod_config.mobile_mode = !state.mod_config.mobile_mode;
                            crate::rms::save_mobile_mode(state.mod_config.mobile_mode);
                            state.mobile_touch.reset_controls();
                        }
                        2 => {
                            state.mod_config.show_world_chat = !state.mod_config.show_world_chat;
                            prefs_dirty = true;
                        }
                        _ => {
                            state.mod_config.show_farm_hud = !state.mod_config.show_farm_hud;
                            prefs_dirty = true;
                        }
                    }
                }
            }

            // Menu style selector
            let menu_row_y = body_y + 72.0;
            if classic_mod_selector(
                ui,
                Rect::new(body_x, menu_row_y, col_w, 30.0),
                "Kiểu Menu: Đời mới",
                !state.mod_config.classic_menu,
            ) && state.mod_config.classic_menu
            {
                state.mod_config.classic_menu = false;
                crate::rms::save_mod_prefs(&state.mod_config);
                ui.panel_ui.suppress_outside_click();
                state.push_info_toast("Đã chuyển sang menu đời mới".to_owned());
                return;
            }
            if classic_mod_selector(
                ui,
                Rect::new(body_x + col_w + 8.0, menu_row_y, col_w, 30.0),
                "Kiểu Menu: Đời cũ (Cổ điển)",
                state.mod_config.classic_menu,
            ) && !state.mod_config.classic_menu
            {
                state.mod_config.classic_menu = true;
                crate::rms::save_mod_prefs(&state.mod_config);
                ui.panel_ui.suppress_outside_click();
                state.push_info_toast("Đã chuyển sang Menu Đời Cũ (Cổ điển)".to_owned());
                return;
            }

            // Live Farm Session Telemetry Card
            let farm_y = menu_row_y + 36.0;
            let farm_box = Rect::new(body_x, farm_y, body_w, 56.0);
            draw_rounded_fill(farm_box, 8.0, Color::from_rgba(196, 138, 66, 230));
            draw_rounded_fill(
                Rect::new(farm_box.x + 1.2, farm_box.y + 1.2, farm_box.w - 2.4, farm_box.h - 2.4),
                7.0,
                Color::from_rgba(40, 26, 14, 240),
            );
            let parchment = ui.parchment_text.replace(false);
            let secs = state.farm_stats.started_at.elapsed().as_secs();
            let mins = secs / 60;
            let rem_s = secs % 60;
            ui.draw_txt(
                &format!(
                    "THỐNG KÊ PHIÊN FARM ({mins:02}:{rem_s:02})  |  Quái hạ: {}",
                    state.farm_stats.mobs_killed
                ),
                farm_box.x + 12.0,
                farm_box.y + 21.0,
                13,
                GOLD,
            );
            ui.draw_txt(
                &format!(
                    "TNSM: +{} ({}/h)   |   Vàng: +{} ({}/h)",
                    format_compact_vi(state.farm_stats.power_gained),
                    format_compact_vi(state.farm_stats.power_per_hour()),
                    format_compact_vi(state.farm_stats.gold_gained),
                    format_compact_vi(state.farm_stats.gold_per_hour()),
                ),
                farm_box.x + 12.0,
                farm_box.y + 43.0,
                13,
                Color::from_rgba(145, 255, 175, 255),
            );
            if nro_panel_btn(
                ui,
                Rect::new(farm_box.right() - 86.0, farm_box.y + 13.0, 76.0, 30.0),
                "Reset",
                NroBtnKind::Orange,
            ) {
                state.farm_stats.reset();
                state.push_info_toast("Đã đặt lại thống kê Farm!".to_owned());
            }

            let guide_y = farm_y + 62.0;
            let guide_h = (body_card.bottom() - guide_y - 6.0).clamp(64.0, 86.0);
            let guide_box = Rect::new(body_x, guide_y, body_w, guide_h);
            draw_rounded_fill(guide_box, 8.0, Color::from_rgba(176, 122, 58, 220));
            draw_rounded_fill(
                Rect::new(guide_box.x + 1.2, guide_box.y + 1.2, guide_box.w - 2.4, guide_box.h - 2.4),
                7.0,
                Color::from_rgba(40, 26, 14, 232),
            );
            let lines = [
                "PHÍM TẮT:  F1 Hành trang | F2 Kỹ năng | F3 Nhiệm vụ | F4 Bang | F6 Bảng Mod",
                "AUTO:  T Tàn sát | A Tự đánh | N Auto nhặt | X Xmap | J/K/L Chuyển map",
                "LỆNH MOD:  ts, ak, dc, anhat, neboss, xoaychieu, ar, kv, kb, xoanen, anng, fps",
                "PROFILE & CHỈNH:  pfarm / pboss / pfps | menumoi / menucu | spd1..4 | hp30 / mp25",
            ];
            for (idx, line) in lines.iter().enumerate() {
                ui.draw_txt(
                    line,
                    guide_box.x + 12.0,
                    guide_box.y + 19.0 + idx as f32 * 19.0,
                    12,
                    if idx == 0 { GOLD } else { WHITE },
                );
            }
            ui.parchment_text.set(parchment);
        }
    }

    if prefs_dirty {
        crate::rms::save_mod_prefs(&state.mod_config);
    }
}

fn draw_packet_log_panel(ui: &mut UiController, state: &GameState, panel: Rect) {
    ui.draw_txt(
        "NHẬT KÝ GÓI TIN NRO-PROTOCOL",
        panel.x + 20.0,
        panel.y + 30.0,
        20,
        GOLD,
    );
    for (idx, trace) in state.packet_history.iter().rev().take(16).enumerate() {
        let line = trace.format_line();
        ui.draw_txt(
            &line,
            panel.x + 24.0,
            panel.y + 66.0 + (idx as f32) * 21.0,
            14,
            SKYBLUE,
        );
    }
}

/// Port of C# `Info.paint` (`Info.cs:85-154`) for character overhead chat bubbles:
/// white rounded popup (`PopUp.paintPopUp(..., 0xFFFFFF, false)`), native `myTexture2dgocnhon`
/// speech tail flipped by character direction, and crisp centered text with C# `|<color>|` codes.
fn draw_chat_bubble(
    ui: &UiController,
    assets: &mut AssetStore,
    sx: f32,
    sy: f32,
    dir: i8,
    raw_text: &str,
) {
    let font_ref = ui.legacy_fonts[0]
        .as_ref()
        .map(|(f, _)| f)
        .or(ui.font.as_ref());
    let text_px = 7.5_f32;
    let scale = ui.ui_font_scale(text_px, false);

    // Parse optional C# `|<color_code>|text` prefix (`Info.cs:104-149`).
    let mut color_code = -1_i32;
    let mut cleaned_lines: Vec<(String, Color)> = Vec::new();
    for raw_line in wrap_text(raw_text, 24).into_iter().take(4) {
        let mut display = raw_line;
        if let Some(rest) = display.strip_prefix('|') {
            if let Some((head, tail)) = rest.split_once('|') {
                if let Ok(code) = head.parse::<i32>() {
                    color_code = code;
                }
                let final_text = tail.rsplit_once('|').map_or(tail, |(_, t)| t);
                display = final_text.to_owned();
            }
        }
        let color = match color_code {
            1 | 4 => Color::from_rgba(18, 134, 34, 255),
            2 | 5 => Color::from_rgba(24, 92, 208, 255),
            3 | 7 => Color::from_rgba(196, 26, 24, 255),
            _ => Color::from_rgba(22, 22, 22, 255),
        };
        cleaned_lines.push((display, color));
    }
    if cleaned_lines.is_empty() {
        return;
    }

    let max_line_w = cleaned_lines
        .iter()
        .map(|(line, _)| measure_text(line, font_ref, FONT_RASTER_PX, scale).width)
        .fold(0.0_f32, f32::max);
    let width = (max_line_w + 14.0).clamp(44.0, 128.0);
    let line_h = 10.5_f32;
    let height = 9.0 + cleaned_lines.len() as f32 * line_h;
    let rect = Rect::new(
        (sx - width * 0.5).round(),
        (sy - height - 8.0).round(),
        width.round(),
        height.round(),
    );

    // Crisp white rounded C# speech popup (`PopUp.paintPopUp(..., 0xFFFFFF, false)`)
    let border = Color::from_rgba(32, 32, 32, 240);
    let inner_rim = Color::from_rgba(218, 218, 218, 255);
    draw_rectangle(rect.x + 1.0, rect.y, rect.w - 2.0, rect.h, border);
    draw_rectangle(rect.x, rect.y + 1.0, rect.w, rect.h - 2.0, border);
    draw_rectangle(
        rect.x + 1.0,
        rect.y + 1.0,
        rect.w - 2.0,
        rect.h - 2.0,
        inner_rim,
    );
    draw_rectangle(
        rect.x + 2.0,
        rect.y + 2.0,
        rect.w - 4.0,
        rect.h - 4.0,
        WHITE,
    );

    // Speech pointer tail (`mainImage/myTexture2dgocnhon`, exact `Info.cs:95`)
    let tail_x = (sx + if dir != 1 { 6.0 } else { -12.0 }).clamp(rect.x + 6.0, rect.right() - 14.0);
    let tail_y = rect.bottom() - 1.0;
    if let Some(img) = assets.game_texture("mainImage/myTexture2dgocnhon") {
        let zoom = f32::from(img.zoom).max(1.0);
        let tw = img.texture.width() / zoom;
        let th = img.texture.height() / zoom;
        draw_texture_ex(
            &img.texture,
            tail_x.round(),
            tail_y.round(),
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(tw, th)),
                flip_x: dir != 1,
                ..Default::default()
            },
        );
    } else {
        draw_triangle(
            vec2(tail_x, tail_y),
            vec2(tail_x + 7.0, tail_y),
            vec2(tail_x + if dir != 1 { 5.0 } else { 2.0 }, tail_y + 6.0),
            WHITE,
        );
        draw_line(
            tail_x,
            tail_y,
            tail_x + if dir != 1 { 5.0 } else { 2.0 },
            tail_y + 6.0,
            1.0,
            border,
        );
        draw_line(
            tail_x + 7.0,
            tail_y,
            tail_x + if dir != 1 { 5.0 } else { 2.0 },
            tail_y + 6.0,
            1.0,
            border,
        );
    }

    for (index, (line, color)) in cleaned_lines.iter().enumerate() {
        let lw = measure_text(line, font_ref, FONT_RASTER_PX, scale).width;
        draw_text_ex(
            line,
            (rect.center().x - lw * 0.5).round(),
            (rect.y + 11.5 + index as f32 * line_h).round(),
            TextParams {
                font: font_ref,
                font_size: FONT_RASTER_PX,
                font_scale: scale,
                color: *color,
                ..Default::default()
            },
        );
    }
}

fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for raw_line in text.split('\n') {
        let mut current = String::new();
        for word in raw_line.split_whitespace() {
            if current.chars().count() + word.chars().count() + 1 > max_width && !current.is_empty()
            {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(text.to_owned());
    }
    lines
}

#[cfg(test)]
mod sprite_perf_tests {
    use super::*;
    use crate::assets::{Part, PartImage};

    #[test]
    fn skips_invisible_placeholder_part_icon_and_anchors_fullbody_name_above_body() {
        assert!(is_skipped_part_icon(0));
        assert!(is_skipped_part_icon(-1));
        assert!(is_skipped_part_icon(INVISIBLE_PLACEHOLDER_ICON_ID));
        assert!(!is_skipped_part_icon(17774));

        let mut store = AssetStore::standalone(2, std::env::temp_dir().join("nro_render_label_test"));
        store.parts = vec![
            // Part 0: standard 3-part head
            Part {
                part_type: 0,
                images: vec![PartImage { id: 500, dx: 0, dy: -16 }; 3],
            },
            // Part 1: full-body invisible dummy head (icon 2955)
            Part {
                part_type: 0,
                images: vec![PartImage { id: INVISIBLE_PLACEHOLDER_ICON_ID, dx: 0, dy: 0 }; 3],
            },
            // Part 2: full-body torso/sprite (dy = -44)
            Part {
                part_type: 1,
                images: vec![PartImage { id: 17775, dx: -16, dy: -44 }; 17],
            },
        ];

        // Normal 3-part character uses head top: sy + (-16 - 34) = sy - 50
        assert_eq!(character_label_anchor_y(&store, 0, 200.0, 0, 2), 150.0);
        // Full-body costume (head=2955) falls back to body top: sy + (-44 - 16) = sy - 60
        assert_eq!(character_label_anchor_y(&store, 0, 200.0, 1, 2), 140.0);
    }

    #[test]
    fn noel_costumes_match_all_fullbody_frames_and_only_their_own_parts() {
        for index in 0..7_i16 {
            let head = 2361 + index * 3;
            for cf in 0..33 {
                let pose = extended_fullbody_pose_override(head, head + 1, head + 2, cf, None).unwrap();
                assert_eq!(pose.icon_id, 31741 + index * 34 + cf as i16);
                assert!(pose.rel_x < 0 && pose.rel_y < 0);
            }
            assert!(extended_fullbody_pose_override(head, head + 1, head + 2, 33, None).is_none());
            assert!(extended_fullbody_pose_override(head, head + 1, head + 5, 8, None).is_none());
            assert!(extended_fullbody_pose_override(head + 1, head + 2, head + 3, 0, None).is_none());
        }
    }

    #[test]
    fn custom_fullbody_costumes_use_native_nro_run_and_dedicated_cf8_fly() {
        let cases = [
            ((2334, 2335, 2336), 17813_i16), // #1811 Fleurdelys
            ((2331, 2332, 2333), 17817_i16), // #1810 Makima
            ((2328, 2329, 2330), 17823_i16), // #1809 Nữ Saiyan Hắc Ám
            ((2317, 2318, 2319), 17831_i16), // #1806 Goku SSJ5
            ((2337, 2338, 2339), 17851_i16), // #1812 Super Saiyan 100
            ((2340, 2341, 2342), 17871_i16), // #1813 Vương Lâm
            ((2343, 2344, 2345), 17904_i16), // #1815 Lý Mộ Uyển
            ((2346, 2347, 2348), 17924_i16), // #1816 Goku Cầu Vồng
            ((2349, 2350, 2351), 17944_i16), // #1817 Luffy Gear 4
        ];
        for ((h, b, l), fly_icon) in cases {
            // Native 5-frame NRO grounded run (CF 2..6) and Idle (CF 0) stay on standard `Part` slots
            for cf in [0, 1, 2, 3, 4, 5, 6, 7] {
                assert!(extended_fullbody_pose_override(h, b, l, cf, Some(12)).is_none());
            }
            // Dedicated forward/horizontal fly on CF 8
            assert_eq!(
                extended_fullbody_pose_override(h, b, l, 8, None)
                    .unwrap()
                    .icon_id,
                fly_icon
            );
        }
        assert!(extended_fullbody_pose_override(2325, 2326, 2327, 8, None).is_none());
    }

    #[test]
    fn showcase_bag_clamps_oversized_van_hon_phien_and_preserves_small_flags() {
        // #1814 Vạn Hồn Phiên logical size is 120x140 -> at 4.0x scale would be 480x560.
        let (w, h) = fit_showcase_bag_size(120.0, 140.0, 4.0, 140.0, 180.0);
        assert!(w <= 140.01 && h <= 180.01);
        assert!((w / h - 120.0 / 140.0).abs() < 0.01);

        // Regular small clan flag (24x32 at 2.6x = 62.4x83.2) stays untouched.
        let (sw, sh) = fit_showcase_bag_size(24.0, 32.0, 2.6, 140.0, 180.0);
        assert!((sw - 62.4).abs() < 0.01);
        assert!((sh - 83.2).abs() < 0.01);
    }

    #[test]
    fn sync_parts_from_equipment_preserves_masked_costume_until_unequipped() {
        let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
        state.player.gender = 1;
        state.player.head = 2340;
        state.player.body = 2341;
        state.player.leg = 2342;
        state.player.visuals.masked = true;
        state.item_templates.insert(
            237,
            crate::state::ItemTemplate {
                id: 237,
                item_type: 0,
                part: 70,
                ..Default::default()
            },
        );
        state.item_templates.insert(
            249,
            crate::state::ItemTemplate {
                id: 249,
                item_type: 1,
                part: 71,
                ..Default::default()
            },
        );
        state.item_templates.insert(
            1813,
            crate::state::ItemTemplate {
                id: 1813,
                item_type: 5,
                part: -1,
                ..Default::default()
            },
        );
        state.player.equipment = vec![None; 9];
        state.player.equipment[0] = Some(ItemEntry {
            slot: 0,
            template_id: 237,
            quantity: 1,
            info: String::new(),
            content: String::new(),
            options: Vec::new(),
        });
        state.player.equipment[1] = Some(ItemEntry {
            slot: 1,
            template_id: 249,
            quantity: 1,
            info: String::new(),
            content: String::new(),
            options: Vec::new(),
        });
        state.player.equipment[5] = Some(ItemEntry {
            slot: 5,
            template_id: 1813,
            quantity: 1,
            info: String::new(),
            content: String::new(),
            options: Vec::new(),
        });

        // Must NOT overwrite Vương Lâm (2340, 2341, 2342) with Zealot (70, 71).
        state.player.sync_parts_from_equipment(&state.item_templates);
        assert_eq!((state.player.head, state.player.body, state.player.leg), (2340, 2341, 2342));

        // Once the costume is unequipped (slot 5 = None), Zealot armor is restored cleanly.
        state.player.equipment[5] = None;
        state.player.sync_parts_from_equipment(&state.item_templates);
        assert_eq!((state.player.body, state.player.leg), (70, 71));
    }

    #[test]
    fn combat_flag_sits_cleanly_above_player_name_without_overlap() {
        let name_baseline = 132.0; // e.g. head_y=150, ACTOR_NAME_HEAD_GAP=18
        let name_visual_top = name_baseline - f32::from(ACTOR_NAME_SIZE) - 1.0; // glyphs + 1px outline = 122.0
        for tick in [0_u64, 10, 11, 13, 14, 19] {
            let flag_bottom = combat_flag_bottom_y(name_baseline, tick);
            assert!(
                flag_bottom <= name_visual_top - 2.0,
                "tick={tick}: flag bottom ({flag_bottom}) must clear name top ({name_visual_top})"
            );
        }
    }

    #[test]
    fn dropped_item_overhead_positions_clear_item_top_and_focus_arrow() {
        let sy = 300.0;
        for item_h in [15.0_f32, 20.0, 32.0] {
            let item_top = sy + MAP_ITEM_BOTTOM_OFFSET - item_h;
            let (arrow_y, unselected_label_y) = map_item_overhead_positions(sy, item_h, false);
            let (_, selected_label_y) = map_item_overhead_positions(sy, item_h, true);
            assert!(unselected_label_y <= item_top - 5.0);
            assert!(arrow_y <= item_top - 3.0);
            assert!(selected_label_y <= arrow_y - 9.0);
        }
    }
}
