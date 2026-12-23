use super::{panel_layout::*, *};
#[path = "inventory_ui.rs"]
mod inventory_ui;
pub(super) use inventory_ui::draw_item_confirmation;
use inventory_ui::{draw_inventory, draw_item_detail};
#[path = "skill_ui.rs"]
mod skill_ui;
use skill_ui::{SkillSelection, draw_skill_detail, draw_skill_list};
#[path = "secondary_panels.rs"]
mod secondary_panels;
use secondary_panels::ShopSelection;
#[path = "clan_ui.rs"]
mod clan_ui;
#[path = "pet_ui.rs"]
mod pet_ui;
#[path = "social_ui.rs"]
mod social_ui;
#[path = "trade_ui.rs"]
mod trade_ui;
pub(super) use trade_ui::draw_trade_invite;
#[path = "combine_ui.rs"]
mod combine_ui;
#[path = "boss_radar_ui.rs"]
mod boss_radar_ui;
#[path = "radar_book.rs"]
mod radar_book;
#[path = "stat_details_ui.rs"]
mod stat_details_ui;
#[path = "unified_menu_ui.rs"]
pub(super) mod unified_menu_ui;

const BORDER: Color = Color::from_rgba(112, 82, 35, 255);
const HEADER: Color = Color::from_rgba(152, 123, 85, 255);
const LIST: Color = Color::from_rgba(247, 232, 204, 255);
const SEPARATOR: Color = Color::from_rgba(202, 186, 162, 255);
const SELECTED: Color = Color::from_rgba(176, 225, 154, 255);
const GREEN_INK: Color = Color::from_rgba(35, 103, 37, 255);

fn draw_list_row_card(rect: Rect, fill: Color) {
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
    draw_rectangle_lines(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        1.0,
        Color::from_rgba(210, 194, 170, 235),
    );
    draw_line(
        rect.x,
        rect.bottom(),
        rect.right(),
        rect.bottom(),
        1.5,
        Color::from_rgba(184, 166, 140, 255),
    );
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum FunctionsSubmenu {
    #[default]
    Root,
    Account,
    Option,
    GameInfo,
}

#[derive(Default)]
pub(super) struct PanelUi {
    last_panel: Option<ActivePanel>,
    outside: OutsideClick,
    list: ScrollState,
    detail: ScrollState,
    item: Option<ItemSelection>,
    item_focus: Option<(ItemContainer, usize)>,
    skill: Option<SkillSelection>,
    shop: Option<ShopSelection>,
    shop_pointer_choice: Option<(usize, usize)>,
    shop_offsets: Vec<f32>,
    tabs: ScrollState,
    zone_row: Option<usize>,
    zone_pointer_choice: Option<usize>,
    combat_flag_row: Option<(i8, f32)>,
    stats: stat_details_ui::StatDetailsUi,
    pet: pet_ui::PetPanelUi,
    pub(super) clan: clan_ui::ClanPanelUi,
    pub(super) trade_amount_input: String,
    pub(super) trade_amount_focused: bool,
    pub(super) trade_item_slot: Option<usize>,
    trade: trade_ui::TradeUi,
    trade_fonts: [std::cell::OnceCell<Option<Font>>; 2],
    context_menu: ContextMenuState,
    skill_row: Option<usize>,
    inventory_page: usize,
    npc_strip: ScrollState,
    npc_speech: ScrollState,
    npc_signature: Option<(i16, String, Vec<String>)>,
    npc_keyboard_focus: bool,
    npc_pointer_choice: Option<usize>,
    npc_open_at: Option<crate::clock::Instant>,
    sidebar_open_at: Option<crate::clock::Instant>,
    functions_submenu: FunctionsSubmenu,
    functions_row: Option<usize>,
    functions_pointer_choice: Option<usize>,
    capsule_filter: usize,
    pub(super) capsule_query: String,
    capsule_search_focused: bool,
    boss_radar_search: boss_radar_ui::Search,
    radar_book: radar_book::Book,
    box_right_list: ScrollState,
    box_narrow_tab: usize,
    combine: combine_ui::CombinePanelUi,
    item_align_right: bool,
    bo_mong_tab: usize,
    pub(super) mod_discard_set_picker: bool,
    unified: unified_menu_ui::UnifiedMenuState,
}

impl PanelUi {
    pub(super) fn capsule_has_keyboard(&self) -> bool {
        self.capsule_search_focused
    }

    pub(super) fn wants_boss_radar_keyboard(&self) -> bool {
        self.boss_radar_search.focused
    }

    pub(super) fn boss_radar_query(&self) -> &str {
        &self.boss_radar_search.query
    }

    pub(super) fn blur_boss_radar(&mut self) {
        self.boss_radar_search.focused = false;
    }

    pub fn closed(&mut self) {
        self.last_panel = None;
        self.sidebar_open_at = None;
        self.outside = OutsideClick::default();
        self.item = None;
        self.item_focus = None;
        self.skill = None;
        self.shop = None;
        self.shop_pointer_choice = None;
        self.stats.deactivate();
        self.pet.reset();
        self.clan.reset();
        self.skill_row = None;
        self.context_menu = ContextMenuState::default();
        self.npc_signature = None;
        self.npc_pointer_choice = None;
        self.functions_submenu = FunctionsSubmenu::Root;
        self.functions_row = None;
        self.functions_pointer_choice = None;
        self.zone_row = None;
        self.zone_pointer_choice = None;
        self.capsule_filter = 0;
        self.capsule_query.clear();
        self.capsule_search_focused = false;
        self.box_right_list = ScrollState::default();
        self.box_narrow_tab = 0;
        self.combine = Default::default();
        self.item_align_right = false;
        self.bo_mong_tab = 0;
        self.mod_discard_set_picker = false;
        self.combat_flag_row = None;
        self.unified.reset();
    }

    pub(super) fn enter(&mut self, panel: ActivePanel) -> bool {
        let was_closed = self.last_panel.is_none();
        if self.last_panel != Some(panel) {
            if was_closed {
                self.sidebar_open_at = Some(crate::clock::Instant::now());
            }
            self.last_panel = Some(panel);
            if panel == ActivePanel::Trade {
                // Keep consent buttons aligned with their hitboxes from the first frame.
                self.sidebar_open_at = None;
                self.trade_amount_input.clear();
                self.trade_amount_focused = false;
                self.trade_item_slot = None;
                self.trade = Default::default();
                self.stats.collapse();
            }
            if panel == ActivePanel::BossRadar {
                self.boss_radar_search = boss_radar_ui::Search::default();
            }
            if panel == ActivePanel::Radar {
                self.radar_book = radar_book::Book::default();
            }
            self.outside.suppress_current_press();
            self.list = ScrollState::default();
            self.detail = ScrollState::default();
            self.item = None;
            self.item_focus = None;
            self.skill = None;
            self.shop = None;
            self.shop_pointer_choice = None;
            self.shop_offsets.clear();
            self.tabs = ScrollState::default();
            self.zone_row = None;
            self.zone_pointer_choice = None;
            self.combat_flag_row = None;
            self.mod_discard_set_picker = false;
            if panel == ActivePanel::CharacterStats {
                self.stats.open();
            }
            if panel == ActivePanel::Pet {
                self.pet.reset();
                self.stats.collapse();
            }
            if matches!(panel, ActivePanel::Box | ActivePanel::Shop) {
                self.stats.collapse();
            }
            if panel == ActivePanel::Clan {
                self.clan.reset();
            }
            self.skill_row = None;
            self.context_menu = ContextMenuState::default();
            self.inventory_page = 0;
            self.functions_submenu = FunctionsSubmenu::Root;
            self.functions_row = None;
            self.functions_pointer_choice = None;
            self.capsule_filter = 0;
            self.capsule_query.clear();
            self.capsule_search_focused = false;
            self.box_right_list = ScrollState::default();
            self.box_narrow_tab = 0;
            self.combine = Default::default();
            self.item_align_right = false;
            return true;
        }
        false
    }

    pub(super) fn dismiss_outside(&mut self, inside: bool, input: ScrollInput) -> bool {
        self.outside.update(inside, input)
    }

    pub(super) fn suppress_outside_click(&mut self) {
        self.outside.suppress_current_press();
    }

    pub(super) fn wants_clan_keyboard(&self) -> bool {
        self.clan.chat_focused
            || self.clan.search_focused
            || self.clan.create_name_focused
            || self.clan.editing_slogan
    }

    pub(super) fn scroll_to(&mut self, offset: f32) {
        self.list.set_offset(if offset.is_finite() {
            offset.max(0.0)
        } else {
            0.0
        });
    }
}

pub(super) fn inspect_bag_item(ui: &mut UiController, state: &mut GameState, slot: usize) -> bool {
    let Some(item) = state.player.inventory.get(slot).and_then(Option::as_ref) else {
        return false;
    };
    if item.quantity <= 0 {
        return false;
    }
    let selection = ItemSelection {
        container: ItemContainer::Bag,
        slot,
        template_id: item.template_id,
    };
    state.active_panel = ActivePanel::Inventory;
    state.selected_inventory_slot = slot;
    state.item_dialog_open = true;
    ui.panel_ui.enter(ActivePanel::Inventory);
    ui.panel_ui.inventory_page = (state.player.equipment.len() + slot) / INVENTORY_PAGE_SIZE;
    let row = (state.player.equipment.len() + slot) % INVENTORY_PAGE_SIZE;
    let visible_height = SidebarLayout::new(ui.view).content.h - 42.0;
    ui.panel_ui
        .list
        .set_offset(((row + 1) as f32 * 48.0 + 6.0 - visible_height).max(0.0));
    ui.panel_ui.item = Some(selection);
    ui.panel_ui.detail = ScrollState::default();
    ui.panel_ui
        .context_menu
        .open(202.0 + (row + 1) as f32 * 48.0 - ui.panel_ui.list.offset);
    true
}

fn close_context(ui: &mut UiController, state: &mut GameState) {
    ui.panel_ui.item = None;
    ui.panel_ui.skill = None;
    ui.panel_ui.shop = None;
    ui.panel_ui.context_menu = ContextMenuState::default();
    state.item_dialog_open = false;
}

pub(super) fn inspect_skill(
    ui: &mut UiController,
    state: &mut GameState,
    template_id: i16,
) -> bool {
    skill_ui::inspect_skill(ui, state, template_id)
}

pub(super) fn inspect_shop_offer(
    ui: &mut UiController,
    state: &mut GameState,
    tab: usize,
    slot: usize,
) -> bool {
    secondary_panels::inspect_shop_offer(ui, state, tab, slot)
}

fn draw_context_actions(
    ui: &mut UiController,
    assets: &mut AssetStore,
    layout: ContextMenuLayout,
    captions: &[String],
) -> Option<ContextMenuEvent> {
    let pointer_input = input(ui, true);
    // Process keys before pointer input so the Enter press that opened this menu
    // cannot also activate its first command.
    let keyboard_event = if ui.input_enabled.get() {
        let previous = is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::Up);
        let next = is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::Down);
        let confirm = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
        ui.panel_ui.context_menu.update_keyboard(
            layout,
            captions.len(),
            i8::from(next) - i8::from(previous),
            confirm,
        )
    } else {
        None
    };
    let click_ready = ui.panel_ui.context_menu.is_ready_for_click();
    let pointer_event = ui
        .panel_ui
        .context_menu
        .update(layout, pointer_input)
        .filter(|ev| click_ready || matches!(ev, ContextMenuEvent::Dismiss));
    ui.capture_pointer(layout.detail);
    ui.capture_pointer(layout.strip);
    let t = ui.panel_ui.context_menu.open_progress();
    let ease = 1.0 - (1.0 - t).powi(3);
    let selected = ui.panel_ui.context_menu.selected_action();
    clip(ui, Some(layout.strip));
    for (index, caption) in captions.iter().enumerate() {
        let mut button = layout.button(index, ui.panel_ui.context_menu.buttons.offset);
        let stagger_dy = (1.0 - ease) * (26.0 + (index.min(5) as f32) * 10.0);
        button.y += stagger_dy;
        let hovered = ui.capture_pointer(button);
        let pressing = hovered && pointer_input.down;
        let focused = selected == Some(index);
        let highlighted = focused || pressing;
        let is_stop = caption.starts_with("Tắt ") || caption.starts_with("Dừng");
        if is_stop || layout.single_click {
            let kind = if is_stop {
                NroBtnKind::Red
            } else if highlighted {
                NroBtnKind::Green
            } else {
                NroBtnKind::Orange
            };
            let label_fs = if button.h >= 68.0 {
                16.5
            } else if button.h >= 44.0 {
                15.0
            } else {
                13.0
            };
            ui.draw_nro_game_button(button, caption, label_fs, kind, highlighted);
            continue;
        }
        let tex = if highlighted {
            "mainImage/myTexture2dbtMenu2"
        } else {
            "mainImage/myTexture2dbtMenu1"
        };
        if !draw_ui_texture(ui, assets, tex, button) {
            rounded(button, 10.0, BORDER);
            rounded(
                Rect::new(button.x + 3.0, button.y + 3.0, button.w - 6.0, button.h - 6.0),
                8.0,
                if highlighted {
                    Color::from_rgba(92, 198, 92, 255)
                } else {
                    Color::from_rgba(221, 156, 43, 255)
                },
            );
        }
        let btn_font = font(ui, true);
        let mut size = if button.h >= 80.0 { 17.5 } else { 15.5 };
        let mut wrapped = lines_with_font(caption, button.w - 14.0, size, btn_font);
        while wrapped.len() as f32 * size * 1.15 > button.h - 14.0 && size > 11.0 {
            size -= 1.0;
            wrapped = lines_with_font(caption, button.w - 14.0, size, btn_font);
        }
        let line_h = size * 1.15;
        let top = button.center().y - wrapped.len() as f32 * line_h * 0.5 + 1.0;
        for (line, line_txt) in wrapped.iter().enumerate() {
            text_with_font(
                ui,
                line_txt,
                vec2(button.center().x, top + line as f32 * line_h),
                size,
                btn_font,
                if highlighted { GREEN_INK } else { INK },
                2,
            );
        }
    }
    clip(ui, None);
    pointer_event.or(keyboard_event)
}

pub(super) fn clip(ui: &UiController, rect: Option<Rect>) {
    let offset = ui.ui_offset.get();
    let pixels = rect.map(|rect| {
        let scale = ui.view.scale;
        let left = ((rect.x + offset.x) * scale).round();
        let top = ((rect.y + offset.y) * scale).round();
        let right = ((rect.x + rect.w + offset.x) * scale).round();
        let bottom = ((rect.y + rect.h + offset.y) * scale).round();
        let x = left.max(0.0) as i32;
        let y = top.max(0.0) as i32;
        let w = (right - left.max(0.0)).max(0.0) as i32;
        let h = (bottom - top.max(0.0)).max(0.0) as i32;
        (x, y, w, h)
    });
    unsafe { get_internal_gl().quad_gl.scissor(pixels) };
}

fn rounded(rect: Rect, radius: f32, color: Color) {
    let radius = radius.min(rect.w * 0.5).min(rect.h * 0.5);
    draw_rectangle(
        rect.x + radius,
        rect.y,
        rect.w - radius * 2.0,
        rect.h,
        color,
    );
    draw_rectangle(
        rect.x,
        rect.y + radius,
        rect.w,
        rect.h - radius * 2.0,
        color,
    );
    for position in [
        vec2(rect.x + radius, rect.y + radius),
        vec2(rect.right() - radius, rect.y + radius),
        vec2(rect.x + radius, rect.bottom() - radius),
        vec2(rect.right() - radius, rect.bottom() - radius),
    ] {
        draw_circle(position.x, position.y, radius, color);
    }
}

fn font(ui: &UiController, bold: bool) -> Option<&Font> {
    ui.legacy_fonts[usize::from(bold)]
        .as_ref()
        .map(|(font, _)| font)
        .or(ui.font.as_ref())
}

fn width(ui: &UiController, value: &str, size: f32, bold: bool) -> f32 {
    measure_text(
        value,
        font(ui, bold),
        FONT_RASTER_PX,
        ui.ui_font_scale(size, bold),
    )
    .width
}

fn width_with_font(value: &str, size: f32, active_font: Option<&Font>) -> f32 {
    measure_text(
        value,
        active_font,
        FONT_RASTER_PX,
        size / f32::from(FONT_RASTER_PX),
    )
    .width
}

fn text_with_font(
    ui: &UiController,
    value: &str,
    position: Vec2,
    size: f32,
    active_font: Option<&Font>,
    color: Color,
    align: u8,
) {
    let scale = size / f32::from(FONT_RASTER_PX);
    let left = match align {
        1 => position.x - measure_text(value, active_font, FONT_RASTER_PX, scale).width,
        2 => position.x - measure_text(value, active_font, FONT_RASTER_PX, scale).width * 0.5,
        _ => position.x,
    };
    let baseline = measure_text("Ág", active_font, FONT_RASTER_PX, scale)
        .offset_y
        .max(size * 0.72);
    let position = snap_to_pixel(vec2(left, position.y + baseline), ui.view.scale);
    draw_text_ex(
        value,
        position.x,
        position.y,
        TextParams {
            font: active_font,
            font_size: FONT_RASTER_PX,
            font_scale: scale,
            color,
            ..Default::default()
        },
    );
}

fn lines_with_font(
    value: &str,
    max_width: f32,
    size: f32,
    active_font: Option<&Font>,
) -> Vec<String> {
    let mut result = Vec::new();
    for paragraph in value.replace('\r', "").split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if width_with_font(&candidate, size, active_font) <= max_width {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                result.push(std::mem::take(&mut line));
            }
            for character in word.chars() {
                let candidate = format!("{line}{character}");
                if !line.is_empty() && width_with_font(&candidate, size, active_font) > max_width {
                    result.push(std::mem::take(&mut line));
                }
                line.push(character);
            }
        }
        result.push(line);
    }
    result
}

fn text(
    ui: &UiController,
    value: &str,
    position: Vec2,
    size: f32,
    bold: bool,
    color: Color,
    align: u8,
) {
    let scale = ui.ui_font_scale(size, bold);
    let font = font(ui, bold);
    let left = match align {
        1 => position.x - measure_text(value, font, FONT_RASTER_PX, scale).width,
        2 => position.x - measure_text(value, font, FONT_RASTER_PX, scale).width * 0.5,
        _ => position.x,
    };
    let baseline = ui.font_baseline(bold, scale);
    let position = snap_to_pixel(vec2(left, position.y + baseline), ui.view.scale);
    draw_text_ex(
        value,
        position.x,
        position.y,
        TextParams {
            font,
            font_size: FONT_RASTER_PX,
            font_scale: scale,
            color,
            ..Default::default()
        },
    );
}

fn lines(ui: &UiController, value: &str, max_width: f32, size: f32, bold: bool) -> Vec<String> {
    let mut result = Vec::new();
    for paragraph in value.replace('\r', "").split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if width(ui, &candidate, size, bold) <= max_width {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                result.push(std::mem::take(&mut line));
            }
            for character in word.chars() {
                let candidate = format!("{line}{character}");
                if !line.is_empty() && width(ui, &candidate, size, bold) > max_width {
                    result.push(std::mem::take(&mut line));
                }
                line.push(character);
            }
        }
        result.push(line);
    }
    result
}

pub(super) fn input(ui: &UiController, horizontal: bool) -> ScrollInput {
    if !ui.input_enabled.get() {
        return ScrollInput::default();
    }
    #[cfg(target_os = "android")]
    if let Some(input) = ui.owned_touch_input() {
        return input;
    }
    let wheel = mouse_wheel();
    ScrollInput {
        pointer: ui.pointer(),
        pressed: is_mouse_button_pressed(MouseButton::Left),
        down: is_mouse_button_down(MouseButton::Left),
        released: is_mouse_button_released(MouseButton::Left),
        wheel: if horizontal && wheel.0.abs() > wheel.1.abs() {
            wheel.0
        } else {
            wheel.1
        },
        dt: get_frame_time(),
    }
}

fn close_button(ui: &UiController, assets: &mut AssetStore, rect: Rect) -> bool {
    ui.capture_pointer(rect);
    if !draw_ui_texture(ui, assets, "mainImage/myTexture2dbtX", rect) {
        rounded(rect, 4.0, Color::from_rgba(222, 88, 20, 255));
        text(
            ui,
            "X",
            rect.point() + vec2(rect.w * 0.5, 4.0),
            rect.h * 0.72,
            true,
            WHITE,
            2,
        );
    }
    ui.pointer_tapped(rect)
}

fn rgb(value: u32) -> Color {
    Color::from_rgba((value >> 16) as u8, (value >> 8) as u8, value as u8, 255)
}

fn native_dialog(assets: &mut AssetStore, rect: Rect, unit: f32) {
    let Some(corner) = assets.game_texture("mainImage/myTexture2dbd3") else {
        rounded(rect, 12.0 * unit, BLACK);
        rounded(
            Rect::new(
                rect.x + 2.0 * unit,
                rect.y + 2.0 * unit,
                rect.w - 4.0 * unit,
                rect.h - 4.0 * unit,
            ),
            10.0 * unit,
            WHITE,
        );
        return;
    };
    for (inset_x, inset_y, inset_w, inset_h, color) in [
        (12.0, 0.0, 26.0, 0.0, BLACK),
        (0.0, 12.0, 0.0, 22.0, BLACK),
        (12.0, 2.0, 24.0, 4.0, WHITE),
        (2.0, 12.0, 4.0, 24.0, WHITE),
    ] {
        draw_rectangle(
            rect.x + inset_x * unit,
            rect.y + inset_y * unit,
            rect.w - inset_w * unit,
            rect.h - inset_h * unit,
            color,
        );
    }
    let zoom = f32::from(corner.zoom);
    for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
        draw_texture_ex(
            &corner.texture,
            if right {
                rect.right() - 14.0 * unit
            } else {
                rect.x
            },
            if bottom {
                rect.bottom() - 12.0 * unit
            } else {
                rect.y
            },
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(0.0, 0.0, 7.0 * zoom, 6.0 * zoom)),
                dest_size: Some(vec2(14.0 * unit, 12.0 * unit)),
                flip_x: right,
                flip_y: bottom,
                ..Default::default()
            },
        );
    }
}

fn native_popup(ui: &UiController, assets: &mut AssetStore, rect: Rect, selected: bool, unit: f32) {
    let image = if selected {
        assets.game_texture("mainImage/myTexture2dimgPopup2")
    } else {
        ui.popup_skin.clone()
    };
    let edge = 20.0 * unit;
    draw_rectangle(
        rect.x + edge,
        rect.y + edge,
        rect.w - edge * 2.0,
        rect.h - edge * 2.0,
        rgb(if selected { 12052656 } else { 16770503 }),
    );
    if let Some(image) = image {
        let source_edge = image.texture.width();
        for (frame, destination) in [
            (0, Rect::new(rect.x, rect.y, edge, edge)),
            (
                1,
                Rect::new(rect.x + edge, rect.y, rect.w - edge * 2.0, edge),
            ),
            (2, Rect::new(rect.right() - edge, rect.y, edge, edge)),
            (
                3,
                Rect::new(rect.x, rect.y + edge, edge, rect.h - edge * 2.0),
            ),
            (
                4,
                Rect::new(
                    rect.right() - edge,
                    rect.y + edge,
                    edge,
                    rect.h - edge * 2.0,
                ),
            ),
            (5, Rect::new(rect.x, rect.bottom() - edge, edge, edge)),
            (
                6,
                Rect::new(
                    rect.x + edge,
                    rect.bottom() - edge,
                    rect.w - edge * 2.0,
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
        rounded(rect, 8.0 * unit, if selected { SELECTED } else { PAPER });
    }
}

fn draw_tab(
    ui: &UiController,
    assets: &mut AssetStore,
    rect: Rect,
    caption: &str,
    selected: bool,
    unit: f32,
) {
    ui.capture_pointer(rect);
    native_popup(ui, assets, rect, selected, unit);
    let captions: Vec<_> = caption.split('\n').collect();
    let top = rect.center().y - captions.len() as f32 * 22.0 * unit * 0.5;
    for (index, caption) in captions.iter().enumerate() {
        text(
            ui,
            caption,
            vec2(rect.center().x, top + index as f32 * 22.0 * unit),
            16.0 * unit,
            false,
            rgb(if selected { 21285 } else { 5592405 }),
            2,
        );
    }
}

fn tab_button(
    ui: &UiController,
    assets: &mut AssetStore,
    rect: Rect,
    caption: &str,
    selected: bool,
    unit: f32,
) -> bool {
    draw_tab(ui, assets, rect, caption, selected, unit);
    ui.pointer_tapped(rect)
}

fn portrait(
    ui: &UiController,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    id: i16,
    rect: Rect,
    bottom: bool,
) {
    if let Some(image) = assets.get_or_load_small_image(id) {
        let size = vec2(image.width, image.height) * 2.0;
        let scale = (rect.w / size.x).min(rect.h / size.y);
        let size = size * scale;
        let position = snap_to_pixel(
            vec2(
                rect.center().x - size.x * 0.5,
                if bottom {
                    rect.bottom() - size.y
                } else {
                    rect.center().y - size.y * 0.5
                },
            ),
            ui.view.scale,
        );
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
    } else if id > 0 && assets.take_missing_icon_request(i32::from(id)) {
        net.send(build_request_icon(i32::from(id)));
    }
}

pub(super) fn scrollbar(ui: &UiController, rect: Rect, offset: f32, length: f32, unit: f32) {
    if length <= rect.h {
        return;
    }
    let track = Rect::new(
        rect.right() - 5.0 * unit,
        rect.y + 2.0 * unit,
        3.0 * unit,
        rect.h - 4.0 * unit,
    );
    let thumb_height = (track.h * rect.h / length).max(16.0 * unit).min(track.h);
    let top = track.y + (track.h - thumb_height) * offset / (length - rect.h).max(1.0);
    draw_rectangle(track.x, track.y, track.w, track.h, SEPARATOR);
    rounded(Rect::new(track.x, top, track.w, thumb_height), unit, HEADER);
    ui.capture_pointer(rect);
}

fn scroll_arrows(
    ui: &UiController,
    _assets: &mut AssetStore,
    rect: Rect,
    offset: f32,
    length: f32,
    unit: f32,
) {
    scrollbar(ui, rect, offset, length, unit);
}

pub(super) fn draw(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) -> bool {
    if state.intrinsic_dialog_open() {
        let enabled = ui.input_enabled.replace(false);
        draw_panel(ui, state, assets, net);
        ui.input_enabled.set(enabled);
        ui.pointer_captured.set(true);
        draw_npc(ui, state, assets, net);
        return true;
    }
    draw_panel(ui, state, assets, net)
}

fn draw_panel(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) -> bool {
    if state.active_panel == ActivePanel::NpcMenu {
        state.item_dialog_open = false;
        ui.panel_ui.item = None;
        ui.panel_ui.skill = None;
        ui.pointer_captured.set(true);
        draw_npc(ui, state, assets, net);
        return true;
    }
    if state.active_panel == ActivePanel::Combine {
        combine_ui::draw(ui, state, assets, net);
        return true;
    }
    if state.active_panel == ActivePanel::Trade {
        trade_ui::draw(ui, state, assets, net);
        return true;
    }
    if unified_menu_ui::draw_unified_menu(ui, state, assets, net) {
        return true;
    }
    if social_ui::draw_bo_mong_panel(ui, state, assets, net) {
        return true;
    }
    if social_ui::draw_capsule_panel(ui, state, assets, net) {
        return true;
    }
    if state.active_panel == ActivePanel::Radar {
        radar_book::draw(ui, state, assets, net);
        return true;
    }
    if state.active_panel == ActivePanel::BossRadar {
        boss_radar_ui::draw(ui, state, assets, net);
        return true;
    }
    if !matches!(
        state.active_panel,
        ActivePanel::MainMenu
            | ActivePanel::Inventory
            | ActivePanel::Equipment
            | ActivePanel::Box
            | ActivePanel::Quests
            | ActivePanel::Skills
            | ActivePanel::Clan
            | ActivePanel::Pet
            | ActivePanel::Friends
            | ActivePanel::Enemies
            | ActivePanel::CapsuleMap
            | ActivePanel::Achievements
            | ActivePanel::CombatFlag
            | ActivePanel::PlayerMenu
            | ActivePanel::LootHistory
            | ActivePanel::WorldChat
            | ActivePanel::ZoneList
            | ActivePanel::Shop
            | ActivePanel::CharacterStats
    ) {
        state.item_dialog_open = false;
        return false;
    }
    if !state.item_dialog_open {
        ui.panel_ui.item = None;
        ui.panel_ui.skill = None;
        ui.panel_ui.shop = None;
        ui.panel_ui.pet.popup = None;
        ui.panel_ui.clan.detail_clan = None;
    }
    let layout = if state.active_panel == ActivePanel::CapsuleMap {
        SidebarLayout::capsule(ui.view)
    } else {
        SidebarLayout::new(ui.view)
    };
    ui.pointer_captured.set(true);
    let pointer_input = input(ui, false);
    let dual_right_bounds = matches!(
        state.active_panel,
        ActivePanel::Pet | ActivePanel::Box | ActivePanel::Shop
    )
    .then(|| pet_ui::right_panel_bounds(ui.view))
    .flatten();
    let external_close = (ui.view.width >= layout.bounds.w + 46.0)
        .then(|| Rect::new(layout.bounds.right() + 6.0, 8.0, 34.0, 34.0));
    let clan_open = state.active_panel == ActivePanel::Clan;
    let confirming_kick = clan_open && state.clan.pending_kick_member.is_some();
    let inside = layout.bounds.contains(pointer_input.pointer)
        || (clan_open && crate::mobile_touch::pointer_in_android_ime_bar(
            ui.view.width, state.mobile_touch.os_keyboard_open, pointer_input.pointer,
        ))
        || dual_right_bounds.is_some_and(|rect| rect.contains(pointer_input.pointer))
        || external_close.is_some_and(|rect| rect.contains(pointer_input.pointer))
        || ui.panel_ui.stats.contains(ui, state, pointer_input.pointer);
    if ui.panel_ui.item.is_none()
        && ui.panel_ui.skill.is_none()
        && ui.panel_ui.shop.is_none()
        && !ui.panel_ui.pet.has_popup()
        && ui.panel_ui.clan.detail_clan.is_none()
        && !confirming_kick
        && state.pending_sale.is_none()
        && state.pending_item_confirmation.is_none()
        && state.consignment_draft.is_none()
        && ui.panel_ui.dismiss_outside(inside, pointer_input)
    {
        if clan_open && (ui.panel_ui.wants_clan_keyboard() || state.mobile_touch.os_keyboard_open) {
            ui.panel_ui.clan.clear_text_focus();
            crate::mobile_touch::dismiss_os_keyboard(state);
        } else {
            state.active_panel = ActivePanel::None;
            state.clear_shop_preview();
            ui.panel_ui.closed();
            return true;
        }
    }
    let enabled = ui.input_enabled.get();
    let context_open = confirming_kick
        || ui.panel_ui.item.is_some()
        || ui.panel_ui.skill.is_some()
        || ui.panel_ui.shop.is_some()
        || ui.panel_ui.pet.has_popup()
        || ui.panel_ui.clan.detail_clan.is_some()
        || state.pending_sale.is_some()
        || state.pending_item_confirmation.is_some()
        || state.consignment_draft.is_some();
    let stats_captured = ui.panel_ui.stats.contains(ui, state, pointer_input.pointer);
    ui.input_enabled
        .set(enabled && !context_open && !stats_captured);
    // Smooth C# `Panel.cs` slide-in from left edge when opening the sidebar box
    let slide_x = if let Some(opened_at) = ui.panel_ui.sidebar_open_at {
        let t = (opened_at.elapsed().as_secs_f32() / 0.22).clamp(0.0, 1.0);
        if t >= 1.0 {
            ui.panel_ui.sidebar_open_at = None;
            0.0
        } else {
            let ease = 1.0 - (1.0 - t).powi(3);
            -(1.0 - ease) * layout.bounds.w
        }
    } else {
        0.0
    };
    if slide_x != 0.0 {
        ui.set_camera_offset(vec2(slide_x, 0.0));
    }
    draw_sidebar_frame(ui, state, assets, net, layout);
    match state.active_panel {
        ActivePanel::MainMenu | ActivePanel::CharacterStats => {
            draw_functions(ui, state, assets, net, layout)
        }
        ActivePanel::Inventory | ActivePanel::Equipment => {
            draw_inventory(ui, state, assets, net, layout)
        }
        ActivePanel::Box => inventory_ui::draw_box_left(ui, state, assets, net, layout),
        ActivePanel::Quests => draw_quest_list(ui, state, assets, layout),
        ActivePanel::Skills => draw_skill_list(ui, state, assets, net, layout),
        ActivePanel::Clan => clan_ui::draw_clan_panel(ui, state, assets, net, layout),
        ActivePanel::Pet => pet_ui::draw_content(ui, state, assets, net, layout),
        ActivePanel::Friends => social_ui::draw_friends(ui, state, assets, net, layout),
        ActivePanel::Enemies => social_ui::draw_enemies(ui, state, assets, net, layout),
        ActivePanel::CapsuleMap => social_ui::draw_capsule_map(ui, state, assets, net, layout),
        ActivePanel::Achievements => social_ui::draw_achievements(ui, state, assets, layout),
        ActivePanel::CombatFlag => social_ui::draw_combat_flag(ui, state, assets, net, layout),
        ActivePanel::PlayerMenu => social_ui::draw_player_menu(ui, state, net, layout),
        ActivePanel::LootHistory => social_ui::draw_loot_history(ui, state, assets, net, layout),
        ActivePanel::WorldChat => social_ui::draw_world_chat(ui, state, assets, net, layout),
        ActivePanel::ZoneList => secondary_panels::draw_zones(ui, state, net, layout),
        ActivePanel::Shop => secondary_panels::draw_shop(ui, state, assets, net, layout),
        _ => {}
    }
    ui.input_enabled.set(enabled && !context_open);
    stat_details_ui::draw(ui, state, net);
    if slide_x != 0.0 {
        ui.set_camera();
    }
    if let Some(right_bounds) = dual_right_bounds {
        ui.input_enabled.set(enabled && !context_open);
        if slide_x != 0.0 {
            ui.set_camera_offset(vec2(-slide_x, 0.0));
        }
        if state.active_panel == ActivePanel::Pet {
            pet_ui::draw_master_panel(ui, state, assets, net, right_bounds);
        } else if matches!(state.active_panel, ActivePanel::Box | ActivePanel::Shop) {
            inventory_ui::draw_box_right_panel(ui, state, assets, net, right_bounds);
        }
        if slide_x != 0.0 {
            ui.set_camera();
        }
    }
    ui.input_enabled.set(enabled);
    if confirming_kick {
        clan_ui::draw_clan_kick_confirmation(ui, state, net);
        return true;
    }
    if state.pending_item_confirmation.is_some() {
        return true;
    }
    if matches!(
        state.active_panel,
        ActivePanel::Inventory | ActivePanel::Equipment | ActivePanel::Box
    ) {
        draw_item_detail(ui, state, assets, net);
    } else if state.active_panel == ActivePanel::Skills {
        draw_skill_detail(ui, state, assets, net);
    } else if state.active_panel == ActivePanel::Shop {
        secondary_panels::draw_shop_detail(ui, state, assets, net);
    } else if state.active_panel == ActivePanel::Pet {
        pet_ui::draw_item_detail(ui, state, assets, net);
    } else if state.active_panel == ActivePanel::Clan {
        clan_ui::draw_clan_detail(ui, state, assets, net);
    }
    true
}

fn draw_sidebar_frame(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    let bounds = layout.bounds;
    draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, BORDER);
    draw_rectangle(
        3.0 * unit,
        0.0,
        bounds.w - 6.0 * unit,
        bounds.h - 3.0 * unit,
        LIST,
    );
    draw_rectangle(
        layout.header.x,
        layout.header.y,
        layout.header.w,
        layout.header.h,
        HEADER,
    );
    clip(ui, Some(layout.header));
    let avatar = match state.active_panel {
        ActivePanel::ZoneList => Some(561),
        ActivePanel::Shop => state
            .npc_dialog
            .as_ref()
            .and_then(|dialog| dialog.avatar)
            .or_else(|| {
                state
                    .target
                    .npc_index
                    .and_then(|index| state.map.npcs.get(index))
                    .map(|npc| npc.avatar)
            }),
        ActivePanel::Pet => {
            if let Some((head, body, leg)) = state.pet_preview_parts() {
                let area = Rect::new(4.0 * unit, 4.0 * unit, 92.0 * unit, 92.0 * unit);
                let bounds = character_sprite_logical_bounds(assets, head, body, leg);
                let (x, y, scale) = bounds.map_or(
                    (area.center().x, area.bottom(), 1.8 * unit),
                    |(min_x, max_x, min_y, max_y)| {
                        let scale = (area.w / (max_x - min_x))
                            .min(area.h / (max_y - min_y))
                            .min(2.8 * unit);
                        (
                            area.center().x - (min_x + max_x) * scale * 0.5,
                            area.center().y - (min_y + max_y) * scale * 0.5,
                            scale,
                        )
                    },
                );
                draw_character_sprite_scaled(assets, net, x, y, scale, 1, 0, head, body, leg);
            }
            None
        }
        ActivePanel::CapsuleMap => None,
        ActivePanel::Box => {
            if pet_ui::dual_panel_enabled(ui.view) || ui.panel_ui.box_narrow_tab == 0 {
                Some(526)
            } else {
                state.head_avatars.get(&state.player.head).copied()
            }
        }
        _ => state.head_avatars.get(&state.player.head).copied(),
    };
    if let Some(avatar) = avatar {
        portrait(
            ui,
            assets,
            net,
            avatar,
            Rect::new(0.0, 0.0, 100.0 * unit, 100.0 * unit),
            true,
        );
        if state.active_panel == ActivePanel::ZoneList {
            let zone_label = state.map.zone_id.to_string();
            text(
                ui,
                &zone_label,
                vec2(50.0 * unit + 1.0, 32.0 * unit + 1.0),
                26.0 * unit,
                true,
                Color::from_rgba(55, 28, 8, 220),
                2,
            );
            text(
                ui,
                &zone_label,
                vec2(50.0 * unit, 32.0 * unit),
                26.0 * unit,
                true,
                WHITE,
                2,
            );
        }
    }
    let left = 120.0 * unit;
    clip(
        ui,
        Some(if state.active_panel == ActivePanel::CapsuleMap {
            layout.header
        } else {
            Rect::new(left, 0.0, bounds.w - left - 4.0 * unit, 100.0 * unit)
        }),
    );
    if state.active_panel == ActivePanel::Pet {
        pet_ui::draw_header(ui, state, assets, layout, left);
    } else if state.active_panel == ActivePanel::CapsuleMap {
        social_ui::draw_capsule_header(ui, state, assets, layout.header);
    } else if state.active_panel == ActivePanel::ZoneList {
        text(
            ui,
            &format!("Khu vực {}", state.map.zone_id),
            vec2(left, 8.0),
            19.0,
            true,
            WHITE,
            0,
        );
        text(
            ui,
            &state.map.map_name,
            vec2(left, 32.0),
            16.0,
            false,
            YELLOW,
            0,
        );
    } else if state.active_panel == ActivePanel::Shop {
        if state.shop_preview.is_active() {
            let badge_x = left;
            let reset_w = 66.0;
            let reset_rect = Rect::new(bounds.right() - reset_w - 8.0, 8.0, reset_w, 22.0);
            text(
                ui,
                "Đang mặc thử",
                vec2(badge_x, 11.0),
                14.0,
                true,
                YELLOW,
                0,
            );
            draw_rectangle(
                reset_rect.x,
                reset_rect.y,
                reset_rect.w,
                reset_rect.h,
                rgb(0x8A3B12),
            );
            draw_rectangle_lines(
                reset_rect.x,
                reset_rect.y,
                reset_rect.w,
                reset_rect.h,
                1.5,
                YELLOW,
            );
            text(
                ui,
                "Mặc lại",
                vec2(reset_rect.center().x, reset_rect.y + 3.0),
                13.0,
                true,
                WHITE,
                2,
            );
            if ui.pointer_tapped(reset_rect) {
                state.clear_shop_preview();
            }
        }
        let offer = state.shop.as_ref().and_then(|shop| {
            shop.selected_offer
                .and_then(|index| shop.tabs.get(shop.active_tab)?.offers.get(index))
        });
        if let Some(template) = offer.and_then(|offer| state.item_templates.get(&offer.template_id))
        {
            let available = bounds.right() - left - 12.0 * unit;
            let title_size = 19.0 * (available / width(ui, &template.name, 19.0, true).max(1.0)).min(1.0);
            text(
                ui,
                &template.name,
                vec2(left + 4.0 * unit, 48.0),
                title_size,
                true,
                WHITE,
                0,
            );
            text(
                ui,
                &format!(
                    "Sức mạnh yêu cầu: {}",
                    native_money(i64::from(template.power_required))
                ),
                vec2(left + 4.0 * unit, 70.0),
                16.0,
                false,
                if state.player.power < i64::from(template.power_required) {
                    YELLOW
                } else {
                    GREEN_INK
                },
                0,
            );
        } else {
            text(ui, "Xin chào!", vec2(left, 28.0), 16.0, false, WHITE, 0);
            text(
                ui,
                if state.shop.as_ref().is_some_and(|shop| shop.shop_type == 1) {
                    "Bạn muốn học gì?"
                } else {
                    "Bạn muốn mua gì?"
                },
                vec2(left, 52.0),
                16.0,
                false,
                WHITE,
                0,
            );
        }
    } else if state.active_panel == ActivePanel::Box
        && (pet_ui::dual_panel_enabled(ui.view) || ui.panel_ui.box_narrow_tab == 0)
    {
        // Exact C# Panel.cs:7307-7312 (`paintItemBoxInfo`): "Rương đồ" + "Đã dùng: X/Y ô"
        let used = state.player.box_items.iter().flatten().count();
        let capacity = state.player.box_items.len();
        text(
            ui,
            "Rương đồ",
            vec2(left, 8.0 * unit),
            19.0 * unit,
            true,
            WHITE,
            0,
        );
        text(
            ui,
            &format!("Đã dùng: {used}/{capacity} ô"),
            vec2(left, 34.0 * unit),
            16.0 * unit,
            true,
            YELLOW,
            0,
        );
    } else if matches!(
        state.active_panel,
        ActivePanel::Inventory | ActivePanel::Equipment | ActivePanel::Box
    ) {
        let vitals = [
            format!(
                "HP: {} / {}",
                native_stat(state.player.hp),
                native_stat(state.player.max_hp)
            ),
            format!(
                "KI: {} / {}",
                native_stat(state.player.mp),
                native_stat(state.player.max_mp)
            ),
            format!("Sức đánh: {}", native_stat(state.player.damage)),
            format!(
                "Giáp: {}, Chí mạng: {}%",
                native_stat(state.player.defense),
                state.player.critical
            ),
        ];
        for (index, value) in vitals.iter().enumerate() {
            text(
                ui,
                value,
                vec2(left + 2.0 * unit, (6.0 + index as f32 * 24.0) * unit),
                16.0 * unit,
                false,
                rgb(5592405),
                0,
            );
            text(
                ui,
                value,
                vec2(left, (4.0 + index as f32 * 24.0) * unit),
                16.0 * unit,
                false,
                rgb(16776960),
                0,
            );
        }
    } else if state.active_panel == ActivePanel::Skills {
        for (index, (value, color)) in [
            (format!("Top {}", state.player.rank), rgb(15723503)),
            ("Điểm tiềm năng".to_owned(), rgb(16776960)),
            (format_number_vi(state.player.potential), rgb(15723503)),
            (
                format!(
                    "Năng động: {}",
                    format_number_vi(i64::from(state.player.activity_points))
                ),
                rgb(16776960),
            ),
        ]
        .iter()
        .enumerate()
        {
            text(
                ui,
                value,
                vec2(bounds.w * 0.5 + 40.0 * unit, 4.0 + index as f32 * 24.0),
                16.0,
                false,
                *color,
                2,
            );
        }
    } else if state.active_panel == ActivePanel::Clan {
        if let Some(clan) = &state.clan.my_clan {
            text(
                ui,
                &clan.name,
                vec2(left, 4.0 * unit),
                18.0 * unit,
                true,
                WHITE,
                0,
            );
            let lines = if ui.panel_ui.clan.sub_tab == 1 {
                [
                    format!("Thành viên: {}/{}", clan.curr_member, clan.max_member),
                    format!("Bang chủ: {}", clan.leader_name),
                    clan.slogan.clone(),
                ]
            } else {
                [
                    format!("Điểm thành tích: {}", clan.power_text),
                    format!("Cấp bang hội: {}", clan.level),
                    format!("Kinh nghiệm: {}", clan.experience_progress()),
                ]
            };
            for (i, line) in lines.iter().enumerate() {
                text(
                    ui,
                    line,
                    vec2(left, (26.0 + i as f32 * 18.0) * unit),
                    14.0 * unit,
                    false,
                    YELLOW,
                    0,
                );
            }
        } else {
            text(
                ui,
                "Chưa vào bang",
                vec2(left + (bounds.w - left - 24.0 * unit) * 0.5, 36.0 * unit),
                18.0 * unit,
                true,
                WHITE,
                2,
            );
        }
    } else if matches!(
        state.active_panel,
        ActivePanel::MainMenu | ActivePanel::CharacterStats
    ) {
        text(
            ui,
            &format!("Ngọc Rồng Chill {}", crate::protocol::CLIENT_BUILD_VERSION),
            vec2(left, 4.0 * unit),
            19.0 * unit,
            true,
            WHITE,
            0,
        );
        text(
            ui,
            &format!("Nhân vật: {}", state.player.name),
            vec2(left, 30.0 * unit),
            16.0 * unit,
            false,
            rgb(16776960),
            0,
        );
        text(
            ui,
            &format!("Máy chủ: {}", crate::login::server_name(state)),
            vec2(left, 54.0 * unit),
            16.0 * unit,
            false,
            YELLOW,
            0,
        );
    } else if state.active_panel == ActivePanel::Quests {
        // Exact C# Panel.cs:7149-7170 (`paintCharInfo`): Name, Thể lực + blue bar, Cấp sức mạnh, Sức mạnh
        text(
            ui,
            &state.player.name,
            vec2(left, 6.0 * unit),
            18.0 * unit,
            true,
            WHITE,
            0,
        );
        text(
            ui,
            "Thể lực",
            vec2(left, 29.0 * unit),
            15.0 * unit,
            true,
            YELLOW,
            0,
        );
        let bar_rect = Rect::new(left + 70.0 * unit, 33.0 * unit, 114.0 * unit, 12.0 * unit);
        draw_ui_texture(ui, assets, "mainImage/myTexture2dMPLost", bar_rect);
        let stamina_ratio = if state.player.max_stamina > 0 {
            (f32::from(state.player.stamina) / f32::from(state.player.max_stamina)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        if let Some(mp_tex) = assets
            .game_texture("mainImage/myTexture2dMP")
            .filter(|_| stamina_ratio > 0.0)
        {
            draw_texture_ex(
                &mp_tex.texture,
                bar_rect.x,
                bar_rect.y,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(
                        0.0,
                        0.0,
                        mp_tex.texture.width() * stamina_ratio,
                        mp_tex.texture.height(),
                    )),
                    dest_size: Some(vec2(bar_rect.w * stamina_ratio, bar_rect.h)),
                    ..Default::default()
                },
            );
        }
        let level_text = state.player_level_text();
        let power_y = if !level_text.is_empty() {
            text(
                ui,
                &level_text,
                vec2(left, 51.0 * unit),
                15.0 * unit,
                true,
                YELLOW,
                0,
            );
            73.0 * unit
        } else {
            54.0 * unit
        };
        text(
            ui,
            &format!("Sức mạnh: {}", format_number_vi(state.player.power)),
            vec2(left, power_y),
            15.0 * unit,
            true,
            YELLOW,
            0,
        );
    } else {
        text(
            ui,
            &state.player.name,
            vec2(left, 4.0 * unit),
            19.0 * unit,
            true,
            WHITE,
            0,
        );
        text(
            ui,
            &format!("Sức mạnh: {}", format_compact_vi(state.player.power)),
            vec2(left, 30.0 * unit),
            16.0 * unit,
            false,
            YELLOW,
            0,
        );
        text(
            ui,
            &format!("Tiềm năng: {}", format_compact_vi(state.player.potential)),
            vec2(left, 54.0 * unit),
            16.0 * unit,
            false,
            YELLOW,
            0,
        );
    }
    clip(ui, None);
    let selected = match state.active_panel {
        ActivePanel::Quests => 0,
        ActivePanel::Inventory | ActivePanel::Equipment | ActivePanel::Box => 1,
        ActivePanel::Skills => 2,
        ActivePanel::Clan => 3,
        _ => 4,
    };
    if state.active_panel == ActivePanel::Pet {
        pet_ui::draw_tabs(ui, assets, layout);
    } else if state.active_panel == ActivePanel::Box {
        if pet_ui::dual_panel_enabled(ui.view) {
            let subheader = Rect::new(
                layout.bounds.x + 3.0 * unit,
                100.0 * unit,
                layout.bounds.w - 6.0 * unit,
                56.0 * unit,
            );
            draw_rectangle(
                subheader.x,
                subheader.y,
                subheader.w,
                subheader.h,
                rgb(15196114),
            );
            text(
                ui,
                "Rương đồ",
                vec2(subheader.center().x, subheader.y + 18.0 * unit),
                20.0 * unit,
                true,
                Color::from_rgba(62, 34, 14, 255),
                2,
            );
        } else {
            let labels = ["Rương\nđồ", "Hành\ntrang"];
            let tab_y = layout.tabs[0].y;
            let tab_h = layout.tabs[0].h;
            let tab_w = 108.0 * unit;
            let gap = 8.0 * unit;
            let total_w = 2.0 * tab_w + gap;
            let start_x = layout.content.x + (layout.content.w - total_w) * 0.5;
            for (index, caption) in labels.iter().enumerate() {
                let rect = Rect::new(start_x + index as f32 * (tab_w + gap), tab_y, tab_w, tab_h);
                let is_sel = ui.panel_ui.box_narrow_tab == index;
                if tab_button(ui, assets, rect, caption, is_sel, unit) && !is_sel {
                    ui.panel_ui.box_narrow_tab = index;
                    ui.panel_ui.list = ScrollState::default();
                    ui.panel_ui.item = None;
                    state.item_dialog_open = false;
                }
            }
        }
    } else if state.active_panel == ActivePanel::CapsuleMap {
        social_ui::draw_capsule_tabs(ui, layout);
    } else if matches!(
        state.active_panel,
        ActivePanel::Shop | ActivePanel::ZoneList
    ) {
        secondary_panels::draw_tabs(ui, state, assets, layout);
    } else if matches!(
        state.active_panel,
        ActivePanel::Friends
            | ActivePanel::Enemies
            | ActivePanel::CombatFlag
            | ActivePanel::PlayerMenu
            | ActivePanel::LootHistory
            | ActivePanel::WorldChat
    ) {
        let banner_title = match state.active_panel {
            ActivePanel::Friends => "Danh Sách Bạn Bè",
            ActivePanel::Enemies => "Danh Sách Kẻ Thù",
            ActivePanel::CombatFlag => "Chọn Cờ PK",
            ActivePanel::PlayerMenu => "Tương Tác Nhân Vật",
            ActivePanel::LootHistory => "Lịch Sử Nhặt Đồ",
            ActivePanel::WorldChat => "Kênh Chat Thế Giới",
            _ => "",
        };
        let subheader = Rect::new(
            layout.bounds.x + 3.0 * unit,
            100.0 * unit,
            layout.bounds.w - 6.0 * unit,
            56.0 * unit,
        );
        draw_rectangle(
            subheader.x,
            subheader.y,
            subheader.w,
            subheader.h,
            rgb(15196114),
        );
        text(
            ui,
            banner_title,
            vec2(subheader.center().x, subheader.y + 18.0 * unit),
            19.0 * unit,
            true,
            Color::from_rgba(62, 34, 14, 255),
            2,
        );
    } else {
        for (index, (caption, destination)) in [
            ("Nhiệm\nVụ", ActivePanel::Quests),
            ("Hành\nTrang", ActivePanel::Inventory),
            ("Kỹ\nNăng", ActivePanel::Skills),
            ("Bang\nHội", ActivePanel::Clan),
            ("Chức\nNăng", ActivePanel::MainMenu),
        ]
        .into_iter()
        .enumerate()
        {
            if tab_button(
                ui,
                assets,
                layout.tabs[index],
                caption,
                selected == index,
                unit,
            ) && selected != index
            {
                state.active_panel = destination;
            }
        }
    }
    draw_rectangle(
        layout.content.x,
        layout.content.y - 4.0 * unit,
        layout.content.w,
        2.0 * unit,
        Color::from_rgba(183, 102, 32, 255),
    );
    if state.active_panel != ActivePanel::Pet {
        draw_currency_footer(ui, state, assets, layout.footer, unit);
    }
    clip(ui, None);
    let close_rect = if ui.view.width >= layout.bounds.w + 46.0 {
        Rect::new(layout.bounds.right() + 6.0, 8.0, 34.0, 34.0)
    } else {
        layout.close
    };
    if close_button(ui, assets, close_rect) {
        state.active_panel = ActivePanel::None;
        state.clear_shop_preview();
    }
}

pub(super) fn draw_currency_footer(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    footer: Rect,
    unit: f32,
) {
    draw_rectangle(footer.x, footer.y, footer.w, footer.h, rgb(11837316));
    draw_rectangle(footer.x, footer.y, footer.w, 2.0 * unit, rgb(13524492));
    let exact_balance = unified_menu_ui::should_use_unified_menu(state.active_panel, state.mod_config.classic_menu);
    let balances = [
        (
            "mainImage/myTexture2dimgMoney",
            state.player.gold,
            19.0,
            16.0,
            45.0,
        ),
        (
            "mainImage/myTexture2dimgDiamond",
            state.player.gems,
            147.0,
            14.0,
            167.0,
        ),
        ("mainImage/luongkhoa", state.player.ruby, 257.0, 14.0, 277.0),
    ];
    for (index, (name, value, icon_x, icon_y, label_x)) in balances.into_iter().enumerate() {
        if let Some(icon) = assets.game_texture(name) {
            let size = vec2(icon.texture.width(), icon.texture.height())
                * (2.0 * unit / f32::from(icon.zoom));
            let center = vec2(footer.x + icon_x * unit, footer.y + icon_y * unit);
            draw_texture_ex(
                &icon.texture,
                center.x - size.x * 0.5,
                center.y - size.y * 0.5,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(size),
                    ..Default::default()
                },
            );
        }
        let right = balances
            .get(index + 1)
            .map_or(footer.w / unit - 4.0, |next| next.2 - 14.0);
        let available = (right - label_x - 2.0) * unit;
        let size = 16.0 * unit;
        let (value, size) = if exact_balance {
            let caption = format_number_vi(value);
            let scale = (available.max(1.0) / width(ui, &caption, size, false).max(1.0)).min(1.0);
            (caption, size * scale)
        } else {
            let caption = (0..=2)
                .rev()
                .map(|precision| native_money_at_precision(value, precision))
                .find(|caption| width(ui, caption, size, false) <= available)
                .unwrap_or_else(|| native_money_at_precision(value, 0));
            (caption, size)
        };
        let y = footer.y + if exact_balance { (footer.h - size) * 0.4 } else { 4.0 * unit };
        clip(
            ui,
            Some(Rect::new(
                footer.x + label_x * unit,
                footer.y,
                available + 2.0 * unit,
                footer.h,
            )),
        );
        text(
            ui,
            &value,
            vec2(footer.x + (label_x + 2.0) * unit, y + 2.0 * unit),
            size,
            false,
            rgb(5592405),
            0,
        );
        text(
            ui,
            &value,
            vec2(footer.x + label_x * unit, y),
            size,
            false,
            rgb(16776960),
            0,
        );
        clip(ui, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_inspection_uses_real_bag_slots_and_opens_the_combined_page() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.equipment.resize(13, None);
        state.player.inventory.resize(60, None);
        state.player.inventory[59] = Some(ItemEntry {
            slot: 59,
            template_id: 13,
            quantity: 99,
            ..Default::default()
        });
        let mut ui = UiController::new(None);
        assert!(inspect_bag_item(&mut ui, &mut state, 59));
        assert_eq!(state.active_panel, ActivePanel::Inventory);
        assert_eq!(ui.panel_ui.inventory_page, 3);
        assert_eq!(ui.panel_ui.item.unwrap().slot, 59);
        assert!(state.item_dialog_open);
        close_context(&mut ui, &mut state);
        assert!(!state.item_dialog_open);
        assert_eq!(state.active_panel, ActivePanel::Inventory);
        assert_eq!(state.selected_inventory_slot, 59);
        assert!(inspect_bag_item(&mut ui, &mut state, 59));
        assert!(!inspect_bag_item(&mut ui, &mut state, 58));
        assert!(!inspect_bag_item(&mut ui, &mut state, usize::MAX));
        assert_eq!(ui.panel_ui.item.unwrap().slot, 59);
        ui.panel_ui.closed();
        assert!(ui.panel_ui.item.is_none());
    }

    #[test]
    fn functions_tab_matches_csharp_str_tool_order() {
        let without_pet: Vec<String> = functions_root_entries(false)
            .into_iter()
            .map(|(label, _, _)| label)
            .collect();
        assert_eq!(
            without_pet,
            vec![
                "Chức năng Mod",
                "Sổ sưu tầm",
                "Mini game",
                "Thông báo",
                "Đổi cờ",
                "Đổi khu vực",
                "Chat thế giới",
                "Tài khoản",
                "Cấu hình",
                "Đổi tài khoản",
            ]
        );
        let with_pet: Vec<String> = functions_root_entries(true)
            .into_iter()
            .map(|(label, _, _)| label)
            .collect();
        assert_eq!(with_pet.len(), 11);
        assert_eq!(with_pet[4], "Đệ tử");
        assert_eq!(with_pet[5], "Đổi cờ");
    }

    #[test]
    fn parse_npc_speech_tag_matches_csharp_chat_popup_formatting() {
        let mut code = -1;
        let r0 = parse_npc_speech_line("|7|Chào mừng", &mut code);
        assert_eq!(r0.text, "Chào mừng");
        assert!(r0.bold);
        assert_eq!(r0.color, Color::from_rgba(204, 24, 24, 255));
        assert_eq!(r0.align, 2);

        let r1 = parse_npc_speech_line("Dòng kế thừa màu đỏ", &mut code);
        assert_eq!(r1.text, "Dòng kế thừa màu đỏ");
        assert_eq!(r1.color, r0.color);

        let r2 = parse_npc_speech_line("--", &mut code);
        assert!(r2.is_divider);

        let r3 = parse_npc_speech_line("|2|0|Căn trái xanh", &mut code);
        assert_eq!(r3.text, "Căn trái xanh");
        assert_eq!(r3.align, 0);
        assert_eq!(r3.color, Color::from_rgba(0, 64, 185, 255));
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FunctionAction {
    OpenPanel(ActivePanel),
    OpenSubmenu(FunctionsSubmenu),
    BackToRoot,
    OpenMiniGame,
    ChangeZone,
    WorldChat,
    ToggleSound,
    ToggleLowGraphics,
    ToggleMobileMode,
    ToggleClassicMenu,
    ChangeAccount,
    None,
}

fn functions_root_entries(have_pet: bool) -> Vec<(String, Color, FunctionAction)> {
    // Exact C# Panel.cs::doFireTool & SoundMn.cs::getSoundOption order and T1.cs labels.
    let mod_red = Color::from_rgba(180, 24, 24, 255);
    let mut entries = vec![
        (
            "Chức năng Mod".to_owned(),
            mod_red,
            FunctionAction::OpenPanel(ActivePanel::ModSettings),
        ),
        (
            "Sổ sưu tầm".to_owned(),
            INK,
            FunctionAction::OpenPanel(ActivePanel::Radar),
        ),
        ("Mini game".to_owned(), INK, FunctionAction::OpenMiniGame),
        (
            "Thông báo".to_owned(),
            INK,
            FunctionAction::OpenSubmenu(FunctionsSubmenu::GameInfo),
        ),
    ];
    if have_pet {
        entries.push((
            "Đệ tử".to_owned(),
            INK,
            FunctionAction::OpenPanel(ActivePanel::Pet),
        ));
    }
    entries.extend([
        (
            "Đổi cờ".to_owned(),
            INK,
            FunctionAction::OpenPanel(ActivePanel::CombatFlag),
        ),
        ("Đổi khu vực".to_owned(), INK, FunctionAction::ChangeZone),
        ("Chat thế giới".to_owned(), INK, FunctionAction::WorldChat),
        (
            "Tài khoản".to_owned(),
            INK,
            FunctionAction::OpenSubmenu(FunctionsSubmenu::Account),
        ),
        (
            "Cấu hình".to_owned(),
            INK,
            FunctionAction::OpenSubmenu(FunctionsSubmenu::Option),
        ),
        (
            "Đổi tài khoản".to_owned(),
            INK,
            FunctionAction::ChangeAccount,
        ),
    ]);
    entries
}

fn functions_submenu_entries(
    submenu: FunctionsSubmenu,
    state: &GameState,
    assets: &AssetStore,
) -> Vec<(String, Color, FunctionAction)> {
    match submenu {
        FunctionsSubmenu::Root => functions_root_entries(state.player.have_pet),
        FunctionsSubmenu::Account => vec![
            (
                "← Quay lại".to_owned(),
                GREEN_INK,
                FunctionAction::BackToRoot,
            ),
            (
                "Thông tin nhân vật".to_owned(),
                INK,
                FunctionAction::OpenPanel(ActivePanel::CharacterStats),
            ),
            (
                "Bạn bè".to_owned(),
                INK,
                FunctionAction::OpenPanel(ActivePanel::Friends),
            ),
            (
                "Kẻ thù".to_owned(),
                INK,
                FunctionAction::OpenPanel(ActivePanel::Enemies),
            ),
            (
                "Lịch sử nhặt đồ".to_owned(),
                INK,
                FunctionAction::OpenPanel(ActivePanel::LootHistory),
            ),
            (
                "Nhật ký kết nối".to_owned(),
                INK,
                FunctionAction::OpenPanel(ActivePanel::PacketLog),
            ),
        ],
        FunctionsSubmenu::Option => vec![
            (
                "← Quay lại".to_owned(),
                GREEN_INK,
                FunctionAction::BackToRoot,
            ),
            (
                format!(
                    "{}   Âm thanh",
                    if state.sound.enabled { "[x]" } else { "[  ]" }
                ),
                INK,
                FunctionAction::ToggleSound,
            ),
            (
                format!(
                    "{}   Đồ họa thấp",
                    if assets.low_graphics { "[x]" } else { "[  ]" }
                ),
                INK,
                FunctionAction::ToggleLowGraphics,
            ),
            (
                format!(
                    "{}   Chế độ Mobile (Cảm ứng)",
                    if state.mod_config.mobile_mode {
                        "[x]"
                    } else {
                        "[  ]"
                    }
                ),
                INK,
                FunctionAction::ToggleMobileMode,
            ),
            (
                format!(
                    "{}   Kiểu Menu: {}",
                    if state.mod_config.classic_menu {
                        "[Cũ]"
                    } else {
                        "[Mới]"
                    },
                    if state.mod_config.classic_menu {
                        "Đời cũ (Cổ điển)"
                    } else {
                        "Đời mới"
                    }
                ),
                INK,
                FunctionAction::ToggleClassicMenu,
            ),
            (
                "Bản đồ dịch chuyển".to_owned(),
                INK,
                FunctionAction::OpenPanel(ActivePanel::Xmap),
            ),
        ],
        FunctionsSubmenu::GameInfo => {
            let mut entries = vec![(
                "← Quay lại".to_owned(),
                GREEN_INK,
                FunctionAction::BackToRoot,
            )];
            if state.logs.is_empty() {
                entries.push((
                    "Chưa có thông báo mới".to_owned(),
                    INK,
                    FunctionAction::None,
                ));
            } else {
                for log in state.logs.iter().rev().take(15) {
                    entries.push((log.clone(), INK, FunctionAction::None));
                }
            }
            entries
        }
    }
}

fn draw_functions(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let entries = functions_submenu_entries(ui.panel_ui.functions_submenu, state, assets);
    let count = entries.len();
    let row_height = 48.0 * layout.unit;
    let length = count as f32 * row_height;
    let input = input(ui, false);
    let click = ui
        .panel_ui
        .list
        .update(layout.content, length, false, input);

    let modern = unified_menu_ui::should_use_unified_menu(state.active_panel, state.mod_config.classic_menu);
    let (keyboard_row, keyboard_activate) = if modern {
        ui.panel_ui.unified.keyboard_rows(count)
    } else {
        (None, false)
    };
    let mut triggered_index = keyboard_row.filter(|_| keyboard_activate);
    if let Some(row) = keyboard_row {
        unified_menu_ui::reveal_keyboard_row(
            &mut ui.panel_ui.list,
            row as f32 * row_height,
            row_height,
            layout.content.h,
            length,
        );
    }
    if !modern && ui.input_enabled.get() && !state.chat_input_open && count > 0 {
        let mut selected_changed = None;
        if is_key_pressed(KeyCode::Down) {
            let next = ui.panel_ui.functions_row.map_or(0, |row| (row + 1) % count);
            ui.panel_ui.functions_row = Some(next);
            selected_changed = Some(next);
        } else if is_key_pressed(KeyCode::Up) {
            let prev = ui
                .panel_ui
                .functions_row
                .map_or(count - 1, |row| (row + count - 1) % count);
            ui.panel_ui.functions_row = Some(prev);
            selected_changed = Some(prev);
        } else if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            triggered_index = ui.panel_ui.functions_row.filter(|&row| row < count);
        }
        if let Some(row) = selected_changed {
            let top = row as f32 * row_height;
            let bottom = top + row_height;
            let max_offset = (length - layout.content.h).max(0.0);
            if top < ui.panel_ui.list.offset {
                ui.panel_ui.list.set_offset(top.clamp(0.0, max_offset));
            } else if bottom > ui.panel_ui.list.offset + layout.content.h {
                ui.panel_ui
                    .list
                    .set_offset((bottom - layout.content.h).clamp(0.0, max_offset));
            }
        }
    }

    clip(ui, Some(layout.content));
    let mut triggered_action = None;
    for (index, (caption, ink_color, action)) in entries.into_iter().enumerate() {
        let row = Rect::new(
            layout.content.x,
            layout.content.y + index as f32 * row_height - ui.panel_ui.list.offset,
            layout.content.w,
            row_height,
        );
        if !row.overlaps(&layout.content) {
            if triggered_index == Some(index) {
                triggered_action = Some(action);
            }
            continue;
        }
        let highlighted = ui.panel_ui.functions_row == Some(index);
        draw_list_row_card(
            Rect::new(row.x, row.y, row.w, row.h - 2.0 * layout.unit),
            rgb(if highlighted { 16383818 } else { 15196114 }),
        );
        let align = if ui.panel_ui.functions_submenu == FunctionsSubmenu::Root {
            2
        } else {
            0
        };
        let text_x = if align == 2 {
            row.center().x
        } else {
            row.x + 16.0 * layout.unit
        };
        text(
            ui,
            &caption,
            vec2(text_x, row.y + 12.0 * layout.unit),
            19.0 * layout.unit,
            true,
            ink_color,
            align,
        );
        if keyboard_row == Some(index) {
            unified_menu_ui::draw_keyboard_focus(row);
        }
        if triggered_index == Some(index) || click.is_some_and(|point| row.contains(point)) {
            ui.panel_ui.functions_row = Some(index);
            ui.panel_ui.functions_pointer_choice = Some(index);
            triggered_action = Some(action);
        }
    }
    clip(ui, None);
    scroll_arrows(
        ui,
        assets,
        layout.content,
        ui.panel_ui.list.offset,
        length,
        layout.unit,
    );

    if let Some(action) = triggered_action {
        perform_function(ui, state, assets, net, action);
    }
}

fn perform_function(
    ui: &mut UiController, state: &mut GameState, assets: &mut AssetStore,
    net: &mut NetworkSession, action: FunctionAction,
) {
    match action {
        FunctionAction::OpenPanel(destination) => {
            ui.panel_ui.functions_submenu = FunctionsSubmenu::Root;
            ui.panel_ui.functions_row = None;
            ui.panel_ui.functions_pointer_choice = None;
            toggle_panel(state, net, destination);
        }
        FunctionAction::OpenSubmenu(submenu) => {
            ui.panel_ui.functions_submenu = submenu;
            ui.panel_ui.functions_row = None;
            ui.panel_ui.functions_pointer_choice = None;
            ui.panel_ui.list = ScrollState::default();
        }
        FunctionAction::BackToRoot => {
            ui.panel_ui.functions_submenu = FunctionsSubmenu::Root;
            ui.panel_ui.functions_row = None;
            ui.panel_ui.functions_pointer_choice = None;
            ui.panel_ui.list = ScrollState::default();
        }
        FunctionAction::OpenMiniGame => {
            state.active_panel = ActivePanel::None;
            let _ = net.send(crate::protocol::build_open_npc(54));
        }
        FunctionAction::ChangeZone => {
            if state.player.dead {
                state.modal_notice = Some("Không thể thực hiện khi đang kiệt sức".to_owned());
            } else {
                toggle_panel(state, net, ActivePanel::ZoneList);
            }
        }
        FunctionAction::WorldChat => {
            if state.player.gems + state.player.ruby < 5 {
                state.modal_notice = Some("Bạn không đủ ngọc để chat kênh thế giới".to_owned());
            } else {
                state.active_panel = ActivePanel::None;
                state.open_chat(crate::state::ChatChannel::Global);
            }
        }
        FunctionAction::ToggleSound => {
            state.sound.toggle_sound();
        }
        FunctionAction::ToggleLowGraphics => {
            assets.low_graphics = !assets.low_graphics;
            crate::rms::save_low_graphics(assets.low_graphics);
        }
        FunctionAction::ToggleMobileMode => {
            state.mod_config.mobile_mode = !state.mod_config.mobile_mode;
            crate::rms::save_mobile_mode(state.mod_config.mobile_mode);
            state.mobile_touch.reset_controls();
            state.push_info_toast(if state.mod_config.mobile_mode {
                "Đã bật chế độ Mobile (Cảm ứng)".to_owned()
            } else {
                "Đã chuyển về chế độ PC".to_owned()
            });
        }
        FunctionAction::ToggleClassicMenu => {
            state.mod_config.classic_menu = !state.mod_config.classic_menu;
            crate::rms::save_mod_prefs(&state.mod_config);
            ui.panel_ui.suppress_outside_click();
            state.push_info_toast(if state.mod_config.classic_menu {
                "Đã chuyển sang Menu Đời Cũ (Cổ điển)".to_owned()
            } else {
                "Đã chuyển sang menu đời mới".to_owned()
            });
        }
        FunctionAction::ChangeAccount => {
            net.close();
            state.active_panel = ActivePanel::None;
            state.map.is_loading = false;
            state.screen = ScreenMode::Login;
            state.login.open(crate::login::LoginStage::ServerList);
        }
        FunctionAction::None => {}
    }
}

fn items(state: &GameState, container: ItemContainer) -> &[Option<ItemEntry>] {
    match container {
        ItemContainer::Bag => &state.player.inventory,
        ItemContainer::Equipment => &state.player.equipment,
        ItemContainer::Box => &state.player.box_items,
    }
}

fn draw_text_list(ui: &mut UiController, layout: SidebarLayout, content: &[(String, bool, Color)]) {
    let unit = layout.unit;
    let rows: Vec<_> = content
        .iter()
        .flat_map(|(value, bold, color)| {
            lines(
                ui,
                value,
                layout.content.w - 24.0 * unit,
                17.0 * unit,
                *bold,
            )
            .into_iter()
            .map(move |line| (line, *bold, *color))
        })
        .collect();
    let length = rows.len() as f32 * 27.0 * unit + 16.0 * unit;
    let input = input(ui, false);
    ui.panel_ui
        .list
        .update(layout.content, length, false, input);
    clip(ui, Some(layout.content));
    let row_step = 27.0 * unit;
    for (index, (line, bold, color)) in rows.iter().enumerate() {
        let y = layout.content.y + 10.0 * unit + index as f32 * row_step - ui.panel_ui.list.offset;
        if y + row_step < layout.content.y || y > layout.content.bottom() {
            continue;
        }
        text(
            ui,
            line,
            vec2(layout.content.x + 12.0 * unit, y),
            17.0 * unit,
            *bold,
            *color,
            0,
        );
    }
    clip(ui, None);
    scrollbar(ui, layout.content, ui.panel_ui.list.offset, length, unit);
}

fn draw_quest_list(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    // Warm parchment-tan backdrop so completed white checklist lines pop cleanly like the C# reference
    draw_rectangle(
        layout.content.x,
        layout.content.y - 2.0 * unit,
        layout.content.w,
        layout.content.h + 2.0 * unit,
        Color::from_rgba(218, 206, 186, 255),
    );
    let map_btn_h = 56.0 * unit;
    let scroll_area = Rect::new(
        layout.content.x,
        layout.content.y,
        layout.content.w,
        (layout.content.h - map_btn_h).max(40.0),
    );

    if let Some(task) = &state.task {
        // Build wrapped lines: (text, font_size, bold, color, align, extra_top_gap)
        struct QuestRow {
            text: String,
            size: f32,
            bold: bool,
            color: Color,
            align: u8,
            step_h: f32,
        }
        let max_w = (scroll_area.w - 30.0 * unit).max(120.0);
        let title_color = Color::from_rgba(84, 74, 62, 255);
        let done_white = Color::from_rgba(250, 248, 244, 255);
        let active_blue = Color::from_rgba(32, 118, 232, 255);
        let locked_ink = Color::from_rgba(78, 70, 58, 255);
        let guide_green = Color::from_rgba(22, 92, 30, 255);

        let mut rows: Vec<QuestRow> = Vec::new();
        // 1. Centered quest title (`Cuộc dạo chơi của Xên`)
        for line in lines(ui, &task.name, max_w, 19.0 * unit, true) {
            rows.push(QuestRow {
                text: line,
                size: 19.0 * unit,
                bold: true,
                color: title_color,
                align: 2,
                step_h: 26.0 * unit,
            });
        }
        rows.push(QuestRow {
            text: String::new(),
            size: 10.0 * unit,
            bold: false,
            color: title_color,
            align: 0,
            step_h: 8.0 * unit,
        });

        // 2. Sub-task checklist: done = bold white, current = bold blue, future = "- ..."
        let current_idx = usize::try_from(task.index).unwrap_or(0);
        for (index, sub) in task.sub_names.iter().enumerate() {
            let total = task.sub_counts.get(index).copied().unwrap_or(-1);
            let (raw_line, color) = if index < current_idx {
                let progress = if total > 0 {
                    format!(" ({total}/{total})")
                } else {
                    String::new()
                };
                (format!("- {sub}{progress}"), done_white)
            } else if index == current_idx {
                let progress = if total > 0 {
                    format!(" ({}/{total})", task.count)
                } else {
                    String::new()
                };
                (format!("- {sub}{progress}"), active_blue)
            } else {
                ("- ...".to_owned(), locked_ink)
            };
            for line in lines(ui, &raw_line, max_w, 17.0 * unit, true) {
                rows.push(QuestRow {
                    text: line,
                    size: 17.0 * unit,
                    bold: true,
                    color,
                    align: 0,
                    step_h: 24.0 * unit,
                });
            }
        }

        // 3. Detailed guide lines in bold dark green below the checklist
        if !task.detail.trim().is_empty() {
            rows.push(QuestRow {
                text: String::new(),
                size: 10.0 * unit,
                bold: false,
                color: guide_green,
                align: 0,
                step_h: 12.0 * unit,
            });
            for line in lines(ui, &task.detail, max_w, 17.0 * unit, true) {
                rows.push(QuestRow {
                    text: line,
                    size: 17.0 * unit,
                    bold: true,
                    color: guide_green,
                    align: 0,
                    step_h: 24.0 * unit,
                });
            }
        }

        let length: f32 = rows.iter().map(|r| r.step_h).sum::<f32>() + 20.0 * unit;
        let ptr_input = input(ui, false);
        ui.panel_ui
            .list
            .update(scroll_area, length, false, ptr_input);
        clip(ui, Some(scroll_area));
        let mut cursor_y = scroll_area.y + 12.0 * unit - ui.panel_ui.list.offset;
        for row in &rows {
            if cursor_y + row.step_h >= scroll_area.y && cursor_y <= scroll_area.bottom() {
                if !row.text.is_empty() {
                    let x = if row.align == 2 {
                        scroll_area.center().x
                    } else {
                        scroll_area.x + 14.0 * unit
                    };
                    text(
                        ui,
                        &row.text,
                        vec2(x, cursor_y),
                        row.size,
                        row.bold,
                        row.color,
                        row.align,
                    );
                }
            }
            cursor_y += row.step_h;
        }
        clip(ui, None);
        scroll_arrows(
            ui,
            assets,
            scroll_area,
            ui.panel_ui.list.offset,
            length,
            unit,
        );
    } else {
        text(
            ui,
            "Chưa nhận được nhiệm vụ từ máy chủ.",
            vec2(scroll_area.center().x, scroll_area.y + 32.0 * unit),
            15.0 * unit,
            true,
            INK,
            2,
        );
    }

    // Centered glossy orange "Bản đồ" button at bottom of Quest tab (exact C# `myTexture2dbtnl` / `myTexture2dbtnlf`)
    let btn_w = 124.0 * unit;
    let btn_h = 38.0 * unit;
    let map_btn = Rect::new(
        layout.content.center().x - btn_w * 0.5,
        layout.content.bottom() - btn_h - 4.0 * unit,
        btn_w,
        btn_h,
    );
    let hovered = ui.capture_pointer(map_btn);
    let tex = if hovered {
        "mainImage/myTexture2dbtnlf"
    } else {
        "mainImage/myTexture2dbtnl"
    };
    if !draw_ui_texture(ui, assets, tex, map_btn) {
        rounded(map_btn, 10.0 * unit, Color::from_rgba(74, 34, 12, 255));
        let inner = Rect::new(
            map_btn.x + 2.0,
            map_btn.y + 2.0,
            map_btn.w - 4.0,
            map_btn.h - 4.0,
        );
        rounded(
            inner,
            8.0 * unit,
            if hovered {
                Color::from_rgba(248, 166, 54, 255)
            } else {
                Color::from_rgba(232, 132, 42, 255)
            },
        );
        rounded(
            Rect::new(inner.x + 4.0, inner.y + 2.0, inner.w - 8.0, inner.h * 0.42),
            6.0 * unit,
            Color::from_rgba(255, 198, 96, 125),
        );
    }
    text(
        ui,
        "Bản đồ",
        vec2(map_btn.center().x, map_btn.y + 12.0 * unit),
        17.0 * unit,
        true,
        Color::from_rgba(68, 30, 8, 255),
        2,
    );
    let (keyboard_row, keyboard_activate) =
        if unified_menu_ui::should_use_unified_menu(state.active_panel, state.mod_config.classic_menu) {
            ui.panel_ui.unified.keyboard_rows(1)
        } else {
            (None, false)
        };
    if keyboard_row.is_some() {
        unified_menu_ui::draw_keyboard_focus(map_btn);
    }
    if ui.pointer_tapped(map_btn) || keyboard_activate {
        state.active_panel = ActivePanel::Xmap;
    }
}

#[derive(Clone, Debug, PartialEq)]
struct NpcSpeechRow {
    text: String,
    bold: bool,
    color: Color,
    align: u8,
    is_divider: bool,
}

fn csharp_chat_popup_style(code: i32) -> (bool, Color) {
    // Exact C# ChatPopup.cs:374-403 color/font mapping
    match code {
        0 => (true, INK),                                 // tahoma_7b_dark
        1 => (true, Color::from_rgba(0, 128, 0, 255)),    // tahoma_7b_green
        2 => (true, Color::from_rgba(0, 64, 185, 255)),   // tahoma_7b_blue
        3 => (false, Color::from_rgba(204, 24, 24, 255)), // tahoma_7_red
        4 => (false, Color::from_rgba(0, 128, 0, 255)),   // tahoma_7_green
        5 => (false, Color::from_rgba(0, 64, 185, 255)),  // tahoma_7_blue
        7 => (true, Color::from_rgba(204, 24, 24, 255)),  // tahoma_7b_red
        8 => (true, Color::from_rgba(184, 134, 11, 255)), // tahoma_7b_yellow (legible on white)
        _ => (false, BLACK),                              // -1: tahoma_7
    }
}

/// Pure single-line parser for `ChatPopup.cs:343-435`.
fn parse_npc_speech_line(raw_line: &str, active_code: &mut i32) -> NpcSpeechRow {
    let trimmed = raw_line.trim_end_matches('\r');
    if trimmed.starts_with("--") {
        return NpcSpeechRow {
            text: String::new(),
            bold: false,
            color: BLACK,
            align: 2,
            is_divider: true,
        };
    }
    let mut align: u8 = 2;
    let mut content = trimmed;
    if let Some(rest) = trimmed.strip_prefix('|') {
        let parts: Vec<&str> = rest.split('|').collect();
        if parts.len() >= 2 {
            if let Ok(code) = parts[0].trim().parse::<i32>() {
                *active_code = code;
                if parts.len() >= 3 {
                    if let Ok(parsed_align) = parts[1].trim().parse::<u8>() {
                        align = parsed_align.min(2);
                        content = parts[2];
                    } else {
                        content = parts[1];
                    }
                } else {
                    content = parts[1];
                }
            }
        }
    }
    let (bold, color) = csharp_chat_popup_style(*active_code);
    NpcSpeechRow {
        text: content.to_owned(),
        bold,
        color,
        align,
        is_divider: false,
    }
}

/// Port of `ChatPopup.cs:343-435`: parses `--` dividers, `|color|text`, `|color|align|text`,
/// and persistent color across subsequent lines, then wraps to `max_width` using the NPC menu fonts.
fn parse_npc_speech_rows(
    ui: &UiController,
    raw: &str,
    max_width: f32,
    body_size: f32,
    script_size: f32,
) -> Vec<NpcSpeechRow> {
    let mut rows = Vec::new();
    let mut active_code: i32 = -1;
    let body_font = font(ui, false);
    let script_font = font(ui, true);
    for raw_line in raw.lines() {
        let parsed = parse_npc_speech_line(raw_line, &mut active_code);
        if parsed.is_divider {
            rows.push(parsed);
            continue;
        }
        let (row_font, row_size) = if parsed.bold {
            (script_font, script_size)
        } else {
            (body_font, body_size)
        };
        let wrapped = lines_with_font(&parsed.text, max_width, row_size, row_font);
        if wrapped.is_empty() {
            rows.push(NpcSpeechRow {
                text: String::new(),
                ..parsed
            });
        } else {
            for line in wrapped {
                rows.push(NpcSpeechRow {
                    text: line,
                    ..parsed
                });
            }
        }
    }
    rows
}

fn draw_npc(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let Some(mut dialog) = state.npc_dialog.clone() else {
        state.active_panel = ActivePanel::None;
        return;
    };
    let signature = (dialog.npc_id, dialog.say.clone(), dialog.options.clone());
    let menu_layout = NpcMenuLayout::new;
    let new_page = ui.panel_ui.npc_signature.as_ref() != Some(&signature);
    if new_page {
        ui.panel_ui.npc_signature = Some(signature);
        ui.panel_ui.npc_strip = ScrollState::default();
        ui.panel_ui.npc_speech = ScrollState::default();
        ui.panel_ui.npc_pointer_choice = None;
        // C# Menu.cs:169 — on PC, menuSelectedItem starts at 0.
        ui.panel_ui.npc_keyboard_focus = true;
        ui.panel_ui.npc_open_at = Some(crate::clock::Instant::now());
        ui.panel_ui.outside = OutsideClick::default();
        dialog.selected = 0;
    }
    let provisional = menu_layout(ui.view, dialog.options.len(), 64.0);
    let unit = provisional.unit;
    let speech_body_size = 17.5 * unit;
    let speech_script_size = 18.0 * unit;
    let speech_row_step = 23.0 * unit;
    let speech_rows = parse_npc_speech_rows(
        ui,
        &dialog.say,
        provisional.speech.w - 36.0 * unit,
        speech_body_size,
        speech_script_size,
    );
    let layout = menu_layout(
        ui.view,
        dialog.options.len(),
        speech_rows.len().max(1) as f32 * speech_row_step + 34.0 * unit,
    );
    let input_enabled = ui.input_enabled.get();
    let portrait_rect = Rect::new(
        layout.speech.x + 14.0 * unit,
        (layout.speech.y - 140.0 * unit).max(3.0 * unit),
        135.0 * unit,
        (140.0 * unit).min(layout.speech.y - 3.0 * unit),
    );
    let action_area = Rect::new(
        layout.strip.x - 26.0 * unit,
        layout.strip.y,
        layout.strip.w + 52.0 * unit,
        layout.strip.h,
    );
    let pointer_input = input(ui, false);
    let inside = layout.speech.contains(pointer_input.pointer)
        || action_area.contains(pointer_input.pointer)
        || portrait_rect.contains(pointer_input.pointer);
    if dialog.remaining_speech_pages.is_none()
        && ui.panel_ui.dismiss_outside(inside, pointer_input)
    {
        state.dismiss_npc_dialog();
        ui.panel_ui.npc_signature = None;
        return;
    }
    let mut activate = None;
    if input_enabled && !dialog.options.is_empty() {
        dialog.selected = dialog.selected.min(dialog.options.len() - 1);
        let previous = dialog.selected;
        if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::Up) {
            ui.panel_ui.npc_keyboard_focus = true;
            dialog.selected = (dialog.selected + dialog.options.len() - 1) % dialog.options.len();
        }
        if is_key_pressed(KeyCode::Right)
            || is_key_pressed(KeyCode::Down)
            || is_key_pressed(KeyCode::Tab)
        {
            ui.panel_ui.npc_keyboard_focus = true;
            dialog.selected = (dialog.selected + 1) % dialog.options.len();
        }
        if is_key_pressed(KeyCode::Home) {
            ui.panel_ui.npc_keyboard_focus = true;
            dialog.selected = 0;
        }
        if is_key_pressed(KeyCode::End) {
            ui.panel_ui.npc_keyboard_focus = true;
            dialog.selected = dialog.options.len() - 1;
        }
        if previous != dialog.selected {
            ui.panel_ui.npc_pointer_choice = None;
            ui.panel_ui
                .npc_strip
                .set_offset(layout.reveal(dialog.selected, ui.panel_ui.npc_strip.offset));
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            activate = Some(dialog.selected);
        }
    }
    let strip_input = input(ui, true);
    let click = ui
        .panel_ui
        .npc_strip
        .update(layout.strip, layout.content_width, true, strip_input);
    let avatar = dialog.avatar.or_else(|| {
        state
            .map
            .npcs
            .iter()
            .find(|npc| i16::from(npc.template_id) == dialog.npc_id)
            .map(|npc| npc.avatar)
    });
    if let Some(avatar) = avatar {
        portrait(ui, assets, net, avatar, portrait_rect, true);
    }
    native_dialog(assets, layout.speech, unit);
    // Calligraphic NPC Nameplate ribbon (`Great Vibes`) tucked along the top edge of the dialog scroll
    let npc_name = state
        .npc_templates
        .iter()
        .find(|template| i16::from(template.id) == dialog.npc_id)
        .map(|template| template.name.trim())
        .filter(|name| !name.is_empty());
    if let Some(name) = npc_name {
        let title_font = font(ui, true);
        let title_size = 21.0 * unit;
        let title_w = width_with_font(name, title_size, title_font);
        let badge_w = (title_w + 34.0 * unit).min(layout.speech.w - 156.0 * unit);
        if badge_w > 64.0 * unit {
            let badge_h = 30.0 * unit;
            let badge_x =
                (layout.speech.right() - badge_w - 18.0 * unit).max(layout.speech.x + 150.0 * unit);
            let badge_y = (layout.speech.y - badge_h * 0.62).max(2.0 * unit);
            let badge = Rect::new(badge_x, badge_y, badge_w, badge_h);
            rounded(badge, 9.0 * unit, BORDER);
            rounded(
                Rect::new(
                    badge.x + 2.0 * unit,
                    badge.y + 2.0 * unit,
                    badge.w - 4.0 * unit,
                    badge.h - 4.0 * unit,
                ),
                7.0 * unit,
                Color::from_rgba(255, 244, 214, 248),
            );
            text_with_font(
                ui,
                name,
                vec2(
                    badge.center().x + 0.8 * unit,
                    badge.y + 2.0 * unit + 0.8 * unit,
                ),
                title_size,
                title_font,
                Color::from_rgba(255, 255, 255, 190),
                2,
            );
            text_with_font(
                ui,
                name,
                vec2(badge.center().x, badge.y + 2.0 * unit),
                title_size,
                title_font,
                Color::from_rgba(128, 48, 8, 255),
                2,
            );
        }
    }
    let speech = Rect::new(
        layout.speech.x + 14.0 * unit,
        layout.speech.y + 12.0 * unit,
        layout.speech.w - 28.0 * unit,
        layout.speech.h - 24.0 * unit,
    );
    let speech_length = speech_rows.len() as f32 * speech_row_step;
    let speech_input = input(ui, false);
    ui.panel_ui
        .npc_speech
        .update(speech, speech_length, false, speech_input);
    clip(ui, Some(speech));
    let body_font = font(ui, false);
    let script_font = font(ui, true);
    for (index, row) in speech_rows.iter().enumerate() {
        let y = speech.y + index as f32 * speech_row_step - ui.panel_ui.npc_speech.offset;
        if row.is_divider {
            draw_rectangle(
                speech.x + 10.0 * unit,
                y + speech_row_step * 0.45,
                speech.w - 20.0 * unit,
                2.0 * unit,
                BLACK,
            );
            continue;
        }
        let x = match row.align {
            0 => speech.x + 4.0 * unit,
            1 => speech.right() - 4.0 * unit,
            _ => speech.center().x,
        };
        let (row_font, row_size) = if row.bold {
            (script_font, speech_script_size)
        } else {
            (body_font, speech_body_size)
        };
        text_with_font(
            ui,
            &row.text,
            vec2(x, y),
            row_size,
            row_font,
            row.color,
            row.align,
        );
    }
    clip(ui, None);
    scrollbar(
        ui,
        speech,
        ui.panel_ui.npc_speech.offset,
        speech_length,
        unit,
    );
    let elapsed_ms = ui
        .panel_ui
        .npc_open_at
        .map_or(1000.0, |t| t.elapsed().as_secs_f32() * 1000.0);
    if dialog.options.is_empty() {
        let caption = if dialog.has_next_speech_page() {
            "Tiếp tục"
        } else {
            "Đóng"
        };
        let close_btn = Rect::new(
            (ui.view.width - 132.0 * unit) * 0.5,
            layout.speech.bottom() + 10.0 * unit,
            132.0 * unit,
            44.0 * unit,
        );
        let hovered = close_btn.contains(ui.pointer()) && input_enabled;
        let tex = if hovered {
            "mainImage/myTexture2dlbtn2"
        } else {
            "mainImage/myTexture2dlbtn"
        };
        if !draw_ui_texture(ui, assets, tex, close_btn) {
            rounded(
                close_btn,
                8.0 * unit,
                if hovered { SELECTED } else { PAPER },
            );
        }
        text_with_font(
            ui,
            caption,
            vec2(close_btn.center().x, close_btn.y + 9.0 * unit),
            18.0 * unit,
            font(ui, true),
            if hovered { GREEN_INK } else { INK },
            2,
        );
        let clicked = elapsed_ms >= 300.0 && ui.pointer_tapped(close_btn);
        if input_enabled
            && !new_page
            && (clicked
                || is_key_pressed(KeyCode::Enter)
                || is_key_pressed(KeyCode::KpEnter)
                || is_key_pressed(KeyCode::Space))
        {
            ui.panel_ui.npc_signature = None;
            if !dialog.next_speech_page() {
                state.dismiss_npc_dialog();
                return;
            }
        }
        state.npc_dialog = Some(dialog);
        return;
    }
    // C# Menu.cs:164-167 — crisp staggered slide-up animation from bottom
    clip(ui, Some(layout.strip));
    for (index, caption) in dialog.options.iter().enumerate() {
        let caption = if dialog.npc_id == 39
            && index == 0
            && caption.split(['\n', '[']).next().is_some_and(|label| label.trim().to_lowercase() == "cửa hàng santa")
        {
            "Cửa Hàng Santa"
        } else {
            caption.as_str()
        };
        let mut button = layout.button(index, ui.panel_ui.npc_strip.offset);
        let stagger = (index as f32) * 18.0;
        let slide_t = ((elapsed_ms - stagger) / 140.0).clamp(0.0, 1.0);
        let ease_out = 1.0 - (1.0 - slide_t) * (1.0 - slide_t);
        button.y += (1.0 - ease_out) * (layout.button_size + 16.0 * unit);
        if !button.overlaps(&layout.strip) {
            continue;
        }
        let pressing = button.contains(ui.pointer())
            && layout.strip.contains(ui.pointer())
            && input_enabled
            && is_mouse_button_down(MouseButton::Left);
        let selected = pressing || (ui.panel_ui.npc_keyboard_focus && index == dialog.selected);
        let texture = if selected {
            "mainImage/myTexture2dbtMenu2"
        } else {
            "mainImage/myTexture2dbtMenu1"
        };
        if !draw_ui_texture(ui, assets, texture, button) {
            rounded(button, 12.0 * unit, BORDER);
            rounded(
                Rect::new(
                    button.x + 3.0 * unit,
                    button.y + 3.0 * unit,
                    button.w - 6.0 * unit,
                    button.h - 6.0 * unit,
                ),
                10.0 * unit,
                Color::from_rgba(221, 156, 43, 255),
            );
        }
        let button_font = font(ui, true);
        let mut size = 19.0 * unit;
        let mut captions = lines_with_font(caption, button.w - 15.0 * unit, size, button_font);
        while captions.len() as f32 * size * 1.15 > button.h - 16.0 * unit && size > 11.0 * unit {
            size -= unit;
            captions = lines_with_font(caption, button.w - 15.0 * unit, size, button_font);
        }
        let line_height = size * 1.15;
        let top = button.center().y - captions.len() as f32 * line_height * 0.5 + 1.0 * unit;
        for (line, caption) in captions.iter().enumerate() {
            text_with_font(
                ui,
                caption,
                vec2(button.center().x, top + line as f32 * line_height),
                size,
                button_font,
                if selected { GREEN_INK } else { INK },
                2,
            );
        }
        if elapsed_ms >= 300.0 && click.is_some_and(|point| button.contains(point)) {
            dialog.selected = index;
            ui.panel_ui.npc_keyboard_focus = true;
            activate = Some(index);
        }
    }
    clip(ui, None);
    if layout.content_width > layout.strip.w {
        let arrow_size = 21.0 * unit;
        for (previous, rect) in [
            (
                true,
                Rect::new(
                    layout.strip.x - arrow_size - 4.0 * unit,
                    layout.strip.center().y - arrow_size * 0.5,
                    arrow_size,
                    arrow_size,
                ),
            ),
            (
                false,
                Rect::new(
                    layout.strip.right() + 4.0 * unit,
                    layout.strip.center().y - arrow_size * 0.5,
                    arrow_size,
                    arrow_size,
                ),
            ),
        ] {
            let available = if previous {
                ui.panel_ui.npc_strip.offset > 0.0
            } else {
                ui.panel_ui.npc_strip.offset + layout.strip.w < layout.content_width
            };
            if available {
                rounded(rect, 3.0 * unit, PAPER);
                text(
                    ui,
                    if previous { "<" } else { ">" },
                    rect.point() + vec2(rect.w * 0.5, unit),
                    20.0 * unit,
                    true,
                    INK,
                    2,
                );
                if ui.capture_pointer(rect) && is_mouse_button_pressed(MouseButton::Left) {
                    let offset = ui.panel_ui.npc_strip.offset
                        + if previous {
                            -layout.button_size - layout.gap
                        } else {
                            layout.button_size + layout.gap
                        };
                    ui.panel_ui.npc_strip.set_offset(
                        offset.clamp(0.0, (layout.content_width - layout.strip.w).max(0.0)),
                    );
                }
            }
        }
    }
    state.npc_dialog = Some(dialog.clone());
    if let Some(index) = activate {
        if let Some(packet) = npc_choice(dialog.npc_id, index) {
            if net.send(packet) {
                state.dismiss_npc_dialog();
                ui.panel_ui.npc_signature = None;
            } else {
                state.modal_notice =
                    Some("Đã mất kết nối máy chủ. Chưa gửi lựa chọn NPC.".to_owned());
            }
        } else {
            state.modal_notice =
                Some("Lựa chọn NPC vượt giới hạn giao thức máy chủ hiện tại.".to_owned());
        }
    }
}
