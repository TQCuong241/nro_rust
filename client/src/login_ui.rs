use super::panel_layout::{ScrollInput, ScrollState};
use super::*;
use crate::login::{
    self, AccountEditorLayout, CreationLayout, DEFAULT_BODIES, DEFAULT_LEGS, EndpointLayout,
    FIELD_HEIGHT, GridDirection, HAIR_IDS, LoginBackdrop, LoginLayout, LoginStage,
    MessageLayout, ServerGrid, TitleLayout, wrap_native_text,
};

const DARK_TEXT: Color = Color::from_rgba(83, 41, 5, 255);
const SELECTED_TEXT: Color = Color::from_rgba(0, 83, 37, 255);
const FIELD_TEXT: Color = Color::from_rgba(122, 17, 37, 255);
const WHITE_TEXT: Color = Color::from_rgba(239, 235, 239, 255);
const LOGIN_FONT_PIXELS: f32 = 18.0;

fn login_logical_font_size(ui: &UiController) -> f32 {
    if cfg!(target_os = "android") {
        return 9.5;
    }
    let density = ui.view.scale.max(1.0);
    (LOGIN_FONT_PIXELS / density).min(13.0)
}

#[derive(Default)]
pub(super) struct LoginUi {
    backdrop: LoginBackdrop,
    accounts: ScrollState,
    menu: ScrollState,
    notice: ScrollState,
    notice_text: String,
    registration: ScrollState,
    registration_focus: Option<(usize, f32)>,
    confirm_clear_data: bool,
    confirm_delete_account: Option<usize>,
}

fn clip(ui: &UiController, rect: Option<Rect>) {
    super::legacy_panels::clip(ui, rect);
}

fn scroll_input(ui: &UiController, horizontal: bool) -> ScrollInput {
    super::legacy_panels::input(ui, horizontal)
}

fn text_width(ui: &UiController, value: &str, bold: bool) -> f32 {
    let original = ui.legacy_fonts[usize::from(bold)].as_ref();
    let logical_size = login_logical_font_size(ui);
    measure_text(
        value,
        original.map(|(font, _)| font).or(ui.font.as_ref()),
        FONT_RASTER_PX,
        logical_size / f32::from(FONT_RASTER_PX),
    )
    .width
}

fn lines(ui: &UiController, value: &str, maximum: f32) -> Vec<String> {
    wrap_native_text(value, maximum, |value| text_width(ui, value, true))
}

fn header(ui: &UiController, zoom: Option<u8>) {
    let build = crate::protocol::CLIENT_BUILD_VERSION;
    let title = format!("Ngọc Rồng Chill {build}");
    let version = zoom.map_or_else(
        || format!("v{} • {build}", crate::protocol::CLIENT_VERSION),
        |zoom| format!(
            "v{} • UI x{} / Map x{zoom}",
            crate::protocol::CLIENT_VERSION,
            crate::assets::UI_RESOURCE_ZOOM,
        ),
    );
    for (caption, top) in [(title.as_str(), 2.0), (version.as_str(), 17.0)] {
        text(
            ui,
            caption,
            ui.view.width - 1.0,
            top + 1.0,
            1,
            false,
            Color::from_rgba(85, 85, 85, 255),
        );
        text(ui, caption, ui.view.width - 2.0, top, 1, false, WHITE_TEXT);
    }
}

fn native_view(ui: &mut UiController, assets: &AssetStore) {
    let viewport = ui.ui_frame.size();
    let mut scale = f32::from(assets.zoom_level);
    if cfg!(target_os = "android") {
        let mobile_scale = (viewport.y / 215.0).min(viewport.x / 360.0);
        scale = mobile_scale.max(scale).clamp(1.0, 8.0);
    }
    ui.view = UiView {
        scale,
        width: viewport.x / scale,
        height: viewport.y / scale,
    };
    ui.set_camera();
    ui.parchment_text.set(false);
}

fn region(image: &GameTexture, source: Rect, destination: Vec2) {
    let zoom = f32::from(image.zoom);
    draw_texture_ex(
        &image.texture,
        destination.x,
        destination.y,
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(
                source.x * zoom,
                source.y * zoom,
                source.w * zoom,
                source.h * zoom,
            )),
            dest_size: Some(source.size()),
            ..Default::default()
        },
    );
}

fn text(ui: &UiController, value: &str, x: f32, y: f32, align: u8, bold: bool, color: Color) {
    text_fitted(ui, value, x, y, 0.0, align, bold, color);
}

fn text_fitted(
    ui: &UiController,
    value: &str,
    x: f32,
    y: f32,
    max_width: f32,
    align: u8,
    bold: bool,
    color: Color,
) {
    let density = ui.view.scale.max(1.0);
    let original = ui.legacy_fonts[usize::from(bold)].as_ref();
    let font = original.map(|(font, _)| font).or(ui.font.as_ref());
    let mut logical_size = login_logical_font_size(ui);
    let mut scale = logical_size / f32::from(FONT_RASTER_PX);
    let mut measured = measure_text(value, font, FONT_RASTER_PX, scale).width;
    if max_width > 0.0 && measured > max_width {
        let ratio = (max_width / measured).clamp(0.55, 1.0);
        logical_size *= ratio;
        scale = logical_size / f32::from(FONT_RASTER_PX);
        measured = measure_text(value, font, FONT_RASTER_PX, scale).width;
    }
    let left = match align {
        1 => x - measured,
        2 => x - measured * 0.5,
        _ => x,
    };
    let top = ui.font_baseline(bold, scale);
    let position = snap_to_pixel(vec2(left, y + top), density);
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

fn popup(ui: &UiController, rect: Rect) {
    if let Some(image) = &ui.popup_skin {
        for (row, position) in [
            (0.0, vec2(rect.x, rect.y)),
            (20.0, vec2(rect.right() - 10.0, rect.y)),
            (50.0, vec2(rect.x, rect.bottom() - 10.0)),
            (70.0, vec2(rect.right() - 10.0, rect.bottom() - 10.0)),
        ] {
            region(image, Rect::new(0.0, row, 10.0, 10.0), position);
        }
        for offset in (0..(rect.w - 20.0).ceil() as usize).step_by(10) {
            region(
                image,
                Rect::new(0.0, 10.0, 10.0, 10.0),
                vec2(rect.x + 10.0 + offset as f32, rect.y),
            );
            region(
                image,
                Rect::new(0.0, 60.0, 10.0, 10.0),
                vec2(rect.x + 10.0 + offset as f32, rect.bottom() - 10.0),
            );
        }
        for offset in (0..(rect.h - 20.0).ceil() as usize).step_by(10) {
            region(
                image,
                Rect::new(0.0, 30.0, 10.0, 10.0),
                vec2(rect.x, rect.y + 10.0 + offset as f32),
            );
            region(
                image,
                Rect::new(0.0, 40.0, 10.0, 10.0),
                vec2(rect.right() - 10.0, rect.y + 10.0 + offset as f32),
            );
        }
        draw_rectangle(
            rect.x + 10.0,
            rect.y + 10.0,
            rect.w - 20.0,
            rect.h - 20.0,
            PAPER,
        );
    } else {
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, PAPER);
    }
}

fn button(ui: &UiController, rect: Rect, label: &str, selected: bool) -> bool {
    let hovered = ui.capture_pointer(rect);
    let focused = hovered || selected;
    let offset = if focused { 3 } else { 0 };
    if let [Some(left), Some(middle), Some(right)] = &ui.button_skin[offset..offset + 3] {
        for position in (10..=(rect.w as i32 - 20)).step_by(10) {
            region(
                middle,
                Rect::new(0.0, 0.0, 10.0, 24.0),
                vec2(rect.x + position as f32, rect.y),
            );
        }
        let remainder = rect.w as i32 % 10;
        if remainder > 0 {
            region(
                middle,
                Rect::new(0.0, 0.0, remainder as f32, 24.0),
                vec2(rect.right() - 10.0 - remainder as f32, rect.y),
            );
        }
        region(left, Rect::new(0.0, 0.0, 10.0, 24.0), rect.point());
        region(
            right,
            Rect::new(0.0, 0.0, 10.0, 24.0),
            vec2(rect.right() - 10.0, rect.y),
        );
    } else {
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, ORANGE);
    }
    let logical_size = login_logical_font_size(ui);
    let label_y = rect.y + (rect.h - 2.0 - logical_size) * 0.5;
    text_fitted(
        ui,
        label,
        rect.center().x,
        label_y,
        (rect.w - 14.0).max(20.0),
        2,
        true,
        if focused { SELECTED_TEXT } else { DARK_TEXT },
    );
    ui.pointer_tapped(rect)
}

#[allow(dead_code)]
fn account_button(
    ui: &UiController,
    assets: &mut AssetStore,
    rect: Rect,
    label: &str,
    selected: bool,
) -> bool {
    let hovered = ui.capture_pointer(rect);
    let focused = hovered || selected;
    if let Some(image) = assets.game_texture(if focused {
        "mainImage/accountbtn2"
    } else {
        "mainImage/accountbtn1"
    }) {
        region(&image, Rect::new(0.0, 0.0, 32.0, 24.0), rect.point());
        let mut left = rect.x + 32.0;
        while left < rect.right() - 32.0 {
            let width = (rect.right() - 32.0 - left).min(32.0);
            region(
                &image,
                Rect::new(32.0, 0.0, width, 24.0),
                vec2(left, rect.y),
            );
            left += width;
        }
        region(
            &image,
            Rect::new(64.0, 0.0, 32.0, 24.0),
            vec2(rect.right() - 32.0, rect.y),
        );
        let logical_size = login_logical_font_size(ui);
        let label_y = rect.y + (rect.h - 2.0 - logical_size) * 0.5;
        text_fitted(
            ui,
            label,
            rect.center().x,
            label_y,
            (rect.w - 12.0).max(20.0),
            2,
            true,
            if focused { SELECTED_TEXT } else { DARK_TEXT },
        );
        ui.pointer_tapped(rect)
    } else {
        button(ui, rect, label, selected)
    }
}

fn input(
    ui: &UiController,
    assets: &mut AssetStore,
    rect: Rect,
    value: &str,
    placeholder: &str,
    focused: bool,
    password: bool,
) -> bool {
    if let Some(image) = assets.game_texture("mainImage/myTexture2dtf") {
        let row = if focused { 81.0 } else { 0.0 };
        region(
            &image,
            Rect::new(0.0, row, 29.0, 27.0),
            rect.point() - vec2(0.0, 1.0),
        );
        region(
            &image,
            Rect::new(0.0, row + 54.0, 29.0, 27.0),
            vec2(rect.right() - 29.0, rect.y - 1.0),
        );
        region(
            &image,
            Rect::new(0.0, row + 27.0, 29.0, 27.0),
            vec2(rect.right() - 58.0, rect.y - 1.0),
        );
        for offset in (0..(rect.w as i32 - 58) / 29).map(|index| index * 29) {
            region(
                &image,
                Rect::new(0.0, row + 27.0, 29.0, 27.0),
                vec2(rect.x + 29.0 + offset as f32, rect.y - 1.0),
            );
        }
    } else {
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, PAPER);
    }
    let full_display = if value.is_empty() {
        placeholder.to_owned()
    } else if password {
        "*".repeat(value.chars().count())
    } else {
        value.to_owned()
    };
    let font = ui.legacy_fonts[1].as_ref();
    let logical_size = login_logical_font_size(ui);
    let text_y = rect.y + (rect.h - logical_size) * 0.5;
    let width = |text: &str| {
        measure_text(
            text,
            font.map(|(font, _)| font).or(ui.font.as_ref()),
            FONT_RASTER_PX,
            logical_size / f32::from(FONT_RASTER_PX),
        )
        .width
    };
    let length = value.chars().count();
    let caret = if focused && ui.login_editor_field == Some(ui.login_field) {
        ui.login_editor.cursor.min(length)
    } else {
        length
    };
    let characters = full_display.chars().collect::<Vec<_>>();
    let mut start = 0;
    while start < caret
        && width(&characters[start..caret].iter().collect::<String>()) > rect.w - 20.0
    {
        start += 1;
    }
    let mut display = characters[start..].iter().collect::<String>();
    while width(&display) > rect.w - 12.0 && !display.is_empty() {
        display.pop();
    }
    if focused && !value.is_empty() {
        let selection = ui.login_editor.selection(value);
        let visible_length = display.chars().count();
        let left = width(
            &display
                .chars()
                .take(selection.start.saturating_sub(start).min(visible_length))
                .collect::<String>(),
        );
        let right = width(
            &display
                .chars()
                .take(selection.end.saturating_sub(start).min(visible_length))
                .collect::<String>(),
        );
        if right > left {
            draw_rectangle(
                rect.x + 6.0 + left,
                (text_y - 1.0).max(rect.y + 2.0),
                right - left,
                (logical_size + 3.0).min(rect.h - 4.0),
                Color::from_rgba(160, 180, 126, 180),
            );
        }
    }
    text(
        ui,
        &display,
        rect.x + 6.0,
        text_y,
        0,
        true,
        if value.is_empty() {
            if focused {
                Color::from_rgba(112, 180, 116, 255)
            } else {
                Color::from_rgba(255, 234, 204, 255)
            }
        } else {
            FIELD_TEXT
        },
    );
    if focused && (get_time() * 2.0) as u64 % 2 == 0 {
        let caret_width = width(&display.chars().take(caret - start).collect::<String>());
        draw_rectangle(
            rect.x + 6.0 + caret_width,
            text_y,
            1.0 / ui.view.scale,
            (logical_size + 1.5).min(rect.h - 4.0),
            FIELD_TEXT,
        );
    }
    let clicked = ui.pointer_tapped(rect);
    if clicked {
        let pointer_x = ui.pointer().x - rect.x - 6.0;
        let closest = (0..=display.chars().count().min(length.saturating_sub(start)))
            .min_by(|left, right| {
                let distance = |position: usize| {
                    (width(&display.chars().take(position).collect::<String>()) - pointer_x).abs()
                };
                distance(*left).total_cmp(&distance(*right))
            })
            .unwrap_or(0);
        ui.login_clicked_caret.set(Some(start + closest));
    }
    clicked
}

fn capture_login_text(ui: &mut UiController, value: &mut String, maximum: usize, secret: bool) {
    if ui.login_editor_field != Some(ui.login_field) {
        ui.login_editor = crate::text_edit::TextEditor::at_end(value);
        ui.login_editor_field = Some(ui.login_field);
        ui.login_repeat = None;
    }
    if let Some(position) = ui.login_clicked_caret.take() {
        ui.login_editor.move_to(position, value, false);
    }
    let control = [KeyCode::LeftControl, KeyCode::RightControl]
        .into_iter()
        .any(|key| is_key_down(key) || is_key_pressed(key));
    let extend = [KeyCode::LeftShift, KeyCode::RightShift]
        .into_iter()
        .any(|key| is_key_down(key) || is_key_pressed(key));
    if control && is_key_pressed(KeyCode::A) {
        ui.login_editor.anchor = 0;
        ui.login_editor.cursor = value.chars().count();
    }
    if control && is_key_pressed(KeyCode::V) {
        if let Some(pasted) = macroquad::miniquad::window::clipboard_get() {
            ui.login_editor.insert(value, &pasted, maximum);
        }
    }
    if control && !secret && (is_key_pressed(KeyCode::C) || is_key_pressed(KeyCode::X)) {
        let selected = ui.login_editor.selected_text(value);
        if !selected.is_empty() {
            macroquad::miniquad::window::clipboard_set(&selected);
            if is_key_pressed(KeyCode::X) {
                ui.login_editor.erase(value, false);
            }
        }
    }
    while let Some(character) = get_char_pressed() {
        if character == crate::text_edit::IME_BACKSPACE_CHAR {
            ui.login_editor.erase(value, true);
        } else if !control {
            ui.login_editor
                .insert(value, &character.to_string(), maximum);
        }
    }
    let held = [
        KeyCode::Backspace,
        KeyCode::Delete,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Home,
        KeyCode::End,
    ]
    .into_iter()
    .find(|key| is_key_pressed(*key) || is_key_down(*key));
    let now = get_time();
    let repeat = match (held, ui.login_repeat) {
        (Some(key), Some((previous, deadline))) if key == previous => {
            if is_key_pressed(key) || now >= deadline {
                ui.login_repeat = Some((key, now + 0.045));
                Some(key)
            } else {
                None
            }
        }
        (Some(key), _) => {
            ui.login_repeat = Some((key, now + 0.4));
            Some(key)
        }
        (None, _) => {
            ui.login_repeat = None;
            None
        }
    };
    match repeat {
        Some(KeyCode::Backspace) => ui.login_editor.erase(value, true),
        Some(KeyCode::Delete) => ui.login_editor.erase(value, false),
        Some(KeyCode::Left) => ui.login_editor.move_by(-1, value, extend),
        Some(KeyCode::Right) => ui.login_editor.move_by(1, value, extend),
        Some(KeyCode::Home) => ui.login_editor.move_to(0, value, extend),
        Some(KeyCode::End) => ui
            .login_editor
            .move_to(value.chars().count(), value, extend),
        _ => {}
    }
}

fn choice_button(
    ui: &UiController,
    assets: &mut AssetStore,
    center: Vec2,
    label: &str,
    selected: bool,
) -> bool {
    let name = if selected {
        "mainImage/myTexture2dbtnlf"
    } else {
        "mainImage/myTexture2dbtnl"
    };
    let size = if let Some(image) = assets.game_texture(name) {
        let size = vec2(image.width(), image.height());
        region(
            &image,
            Rect::new(0.0, 0.0, size.x, size.y),
            center - (size * 0.5).floor(),
        );
        size
    } else {
        vec2(68.0, 25.0)
    };
    let logical_size = login_logical_font_size(ui);
    text_fitted(
        ui,
        label,
        center.x,
        center.y - logical_size * 0.55,
        (size.x - 10.0).max(20.0),
        2,
        true,
        DARK_TEXT,
    );
    ui.pointer_tapped(Rect::new(
        center.x - size.x * 0.5,
        center.y - size.y * 0.5,
        size.x,
        size.y,
    ))
}

fn logo(assets: &mut AssetStore, center: Vec2) {
    if let Some(image) = assets.game_texture("mainImage/logo1") {
        let position = center - vec2(image.width(), image.height()) * 0.5;
        region(
            &image,
            Rect::new(0.0, 0.0, image.width(), image.height()),
            position,
        );
    }
}

fn softkey(ui: &UiController, assets: &mut AssetStore, rect: Rect, label: &str) -> bool {
    let hovered = ui.capture_pointer(rect);
    let focused = hovered && is_mouse_button_down(MouseButton::Left);
    if let Some(image) = assets.game_texture(if focused {
        "mainImage/myTexture2dbtnlf"
    } else {
        "mainImage/myTexture2dbtnl"
    }) {
        region(
            &image,
            Rect::new(0.0, 0.0, image.width(), image.height()),
            rect.point(),
        );
    }
    text(ui, label, rect.center().x, rect.y + 7.0, 2, true, DARK_TEXT);
    ui.pointer_tapped(rect)
}

fn creation_frame(ui: &UiController, assets: &mut AssetStore, rect: Rect) {
    let border = Color::from_rgba(206, 94, 12, 255);
    let fill = Color::from_rgba(218, 201, 180, 255);
    for edge in [
        Rect::new(rect.x + 6.0, rect.y, rect.w - 12.0, rect.h),
        Rect::new(rect.x, rect.y + 6.0, rect.w, rect.h - 12.0),
        Rect::new(rect.x + 7.0, rect.y + 1.0, rect.w - 14.0, rect.h - 2.0),
        Rect::new(rect.x + 1.0, rect.y + 7.0, rect.w - 2.0, rect.h - 14.0),
    ] {
        draw_rectangle_lines(edge.x, edge.y, edge.w, edge.h, 1.0, border);
    }
    draw_rectangle(
        rect.x + 8.0,
        rect.y + 2.0,
        rect.w - 16.0,
        rect.h - 3.0,
        fill,
    );
    draw_rectangle(
        rect.x + 2.0,
        rect.y + 8.0,
        rect.w - 3.0,
        rect.h - 14.0,
        fill,
    );
    if let Some(image) = assets.game_texture("mainImage/myTexture2dbd2") {
        let zoom = f32::from(image.zoom);
        for (point, flip_x, flip_y) in [
            (rect.point(), false, false),
            (vec2(rect.right() - 15.0, rect.y), true, false),
            (vec2(rect.x, rect.bottom() - 15.0), false, true),
            (vec2(rect.right() - 15.0, rect.bottom() - 15.0), true, true),
        ] {
            draw_texture_ex(
                &image.texture,
                point.x,
                point.y,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(0.0, 0.0, 16.0 * zoom, 16.0 * zoom)),
                    dest_size: Some(vec2(16.0, 16.0)),
                    flip_x,
                    flip_y,
                    ..Default::default()
                },
            );
        }
    } else {
        popup(ui, rect);
    }
}

fn menu_selection(state: &mut GameState, count: usize, enabled: bool) -> Option<usize> {
    if !enabled || count == 0 {
        return None;
    }
    state.login.selected = state.login.selected.min(count - 1);
    if is_key_pressed(KeyCode::Up) {
        state.login.selected = (state.login.selected + count - 1) % count;
    }
    if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::Tab) {
        state.login.selected = (state.login.selected + 1) % count;
    }
    (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter))
        .then_some(state.login.selected)
}

fn connect_account(state: &mut GameState, assets: &AssetStore, net: &mut NetworkSession) {
    let viewport = viewport_pixels();
    login::begin_account_login(
        state,
        net,
        viewport.x as i32,
        viewport.y as i32,
        assets.zoom_level,
    );
}

fn input_frame(ui: &UiController, assets: &mut AssetStore, rect: Rect) {
    let border = Color::from_rgba(206, 92, 12, 255);
    for edge in [
        Rect::new(rect.x + 6.0, rect.y, rect.w - 12.0, rect.h),
        Rect::new(rect.x, rect.y + 6.0, rect.w, rect.h - 12.0),
        Rect::new(rect.x + 7.0, rect.y + 1.0, rect.w - 14.0, rect.h - 2.0),
        Rect::new(rect.x + 1.0, rect.y + 7.0, rect.w - 2.0, rect.h - 14.0),
    ] {
        draw_rectangle_lines(edge.x, edge.y, edge.w, edge.h, 1.0, border);
    }
    let paper = Color::from_rgba(218, 201, 180, 255);
    draw_rectangle(
        rect.x + 8.0,
        rect.y + 2.0,
        rect.w - 16.0,
        rect.h - 3.0,
        paper,
    );
    draw_rectangle(
        rect.x + 2.0,
        rect.y + 8.0,
        rect.w - 3.0,
        rect.h - 14.0,
        paper,
    );
    if let Some(image) = assets.game_texture("mainImage/myTexture2dbd2") {
        for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
            let zoom = f32::from(image.zoom);
            draw_texture_ex(
                &image.texture,
                if right { rect.right() - 15.0 } else { rect.x },
                if bottom { rect.bottom() - 15.0 } else { rect.y },
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(0.0, 0.0, 16.0 * zoom, 16.0 * zoom)),
                    dest_size: Some(vec2(16.0, 16.0)),
                    flip_x: right,
                    flip_y: bottom,
                    ..Default::default()
                },
            );
        }
    } else {
        popup(ui, rect);
    }
}

fn message_frame(ui: &UiController, assets: &mut AssetStore, rect: Rect) {
    let half = ((rect.w - 36.0) / 2.0).floor();
    let rgb =
        |value: u32| Color::from_rgba((value >> 16) as u8, (value >> 8) as u8, value as u8, 255);
    for edge in [
        Rect::new(rect.x + 18.0, rect.y, half - 32.0, rect.h),
        Rect::new(rect.x + 18.0 + half + 32.0, rect.y, half - 22.0, rect.h),
        Rect::new(rect.x, rect.y + 8.0, rect.w, rect.h - 17.0),
    ] {
        draw_rectangle_lines(edge.x, edge.y, edge.w, edge.h, 1.0, rgb(9340251));
    }
    for fill in [
        Rect::new(rect.x + 18.0, rect.y + 3.0, half - 32.0, rect.h - 4.0),
        Rect::new(
            rect.x + 18.0 + half + 31.0,
            rect.y + 3.0,
            ((rect.w - 38.0) / 2.0).floor() - 22.0,
            rect.h - 4.0,
        ),
        Rect::new(rect.x + 1.0, rect.y + 6.0, rect.w - 1.0, rect.h - 11.0),
    ] {
        draw_rectangle(fill.x, fill.y, fill.w.max(0.0), fill.h, rgb(15787715));
    }
    for edge in [
        Rect::new(rect.x + 18.0, rect.y + 1.0, half - 32.0, 2.0),
        Rect::new(rect.x + 18.0 + half + 32.0, rect.y + 1.0, half - 12.0, 2.0),
        Rect::new(rect.x + 18.0, rect.bottom() - 2.0, half - 31.0, 2.0),
        Rect::new(
            rect.x + 18.0 + half + 32.0,
            rect.bottom() - 2.0,
            half - 31.0,
            2.0,
        ),
        Rect::new(rect.x + 1.0, rect.y + 11.0, 2.0, rect.h - 18.0),
        Rect::new(rect.right() - 2.0, rect.y + 11.0, 2.0, rect.h - 18.0),
    ] {
        draw_rectangle(edge.x, edge.y, edge.w.max(0.0), edge.h, rgb(14667919));
    }
    for (number, anchor, align_x, align_y) in [
        (1, vec2(rect.x - 3.0, rect.y - 2.0), 0.0, 0.0),
        (3, vec2(rect.right() + 3.0, rect.y - 2.0), 1.0, 0.0),
        (2, vec2(rect.x - 3.0, rect.bottom() + 3.0), 0.0, 1.0),
        (4, vec2(rect.right() + 4.0, rect.bottom() + 2.0), 1.0, 1.0),
        (5, vec2(rect.center().x, rect.y), 0.5, 0.0),
        (6, vec2(rect.center().x, rect.bottom() + 1.0), 0.5, 1.0),
    ] {
        if let Some(image) = assets.game_texture(&format!("mainImage/myTexture2dgoc{number}")) {
            region(
                &image,
                Rect::new(0.0, 0.0, image.width(), image.height()),
                anchor - vec2(image.width() * align_x, image.height() * align_y),
            );
        } else {
            popup(ui, rect);
            break;
        }
    }
}

fn wait_message(ui: &UiController, assets: &mut AssetStore, caption: &str) {
    let layout = MessageLayout::new(ui.view.width, ui.view.height, 1, 11.0);
    message_frame(ui, assets, layout.popup);
    let top = layout.content.y + 8.0;
    if let Some(image) = assets.game_texture("mainImage/myTexture2df") {
        let frames = (image.height() / 16.0) as usize;
        if frames > 0 {
            region(
                &image,
                Rect::new(
                    0.0,
                    ((get_time() * 10.0) as usize % frames * 16) as f32,
                    16.0,
                    16.0,
                ),
                vec2(layout.popup.center().x - 8.0, top - 20.0),
            );
        }
    }
    text(
        ui,
        caption,
        layout.popup.center().x,
        top,
        2,
        true,
        DARK_TEXT,
    );
}

pub(super) fn render_map_wait(ui: &mut UiController, assets: &mut AssetStore) {
    native_view(ui, assets);
    wait_message(ui, assets, "Đang tải bản đồ...");
}

fn resource_bar(ui: &UiController, assets: &mut AssetStore, position: Vec2, percent: usize) {
    let clamped = percent.min(100);
    if assets.game_texture("mainImage/myTexture2dlineColor00").is_none() {
        draw_rectangle(
            position.x,
            position.y + 1.0,
            100.0,
            11.0,
            Color::from_rgba(48, 32, 18, 255),
        );
        draw_rectangle_lines(
            position.x,
            position.y + 1.0,
            100.0,
            11.0,
            1.5,
            Color::from_rgba(210, 152, 68, 255),
        );
        if clamped > 0 {
            draw_rectangle(
                position.x + 1.5,
                position.y + 2.5,
                (clamped as f32 * 0.97).max(2.0),
                8.0,
                Color::from_rgba(72, 224, 96, 255),
            );
        }
        return;
    }
    for (names, pixels) in [
        (["00", "01", "02"], 100.0),
        (["20", "21", "22"], clamped as f32),
    ] {
        clip(ui, Some(Rect::new(position.x, position.y, pixels, 13.0)));
        for (number, offset) in [
            (0, 0.0),
            (1, 15.0),
            (1, 30.0),
            (1, 45.0),
            (1, 60.0),
            (1, 70.0),
            (2, 85.0),
        ] {
            if let Some(image) =
                assets.game_texture(&format!("mainImage/myTexture2dlineColor{}", names[number]))
            {
                region(
                    &image,
                    Rect::new(0.0, 0.0, image.width(), image.height()),
                    position + vec2(offset, 0.0),
                );
            }
        }
        clip(ui, None);
    }
}

fn resource_loading_caption(phase: crate::resources::ResourcePhase, progress: usize) -> String {
    let clamped = progress.min(100);
    match phase {
        crate::resources::ResourcePhase::Downloading => {
            format!("Đang tải dữ liệu... {clamped}%")
        }
        crate::resources::ResourcePhase::AwaitingSize => {
            format!("Đang chuẩn bị dữ liệu... {clamped}%")
        }
        _ => format!("Đang kiểm tra dữ liệu... {clamped}%"),
    }
}

pub(super) fn render_resource_screen(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    native_view(ui, assets);
    let (width, height) = (ui.view.width, ui.view.height);
    clear_background(BLACK);
    header(ui, Some(assets.zoom_level));
    logo(assets, vec2(width / 2.0, height / 2.0 - 32.0));
    let progress = state.resources.percent();
    let caption = resource_loading_caption(state.resources.phase, progress);
    text(
        ui,
        &caption,
        width / 2.0,
        height / 2.0 + 24.0,
        2,
        true,
        WHITE,
    );
    resource_bar(
        ui,
        assets,
        vec2(width / 2.0 - 50.0, height / 2.0 + 45.0),
        progress,
    );
    if button(
        ui,
        Rect::new(width / 2.0 - 34.0, height / 2.0 + 65.0, 76.0, 24.0),
        "Hủy",
        false,
    ) {
        crate::resources::cancel(state, net);
    }
}

fn draw_login_backdrop(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    wrap: bool,
) {
    let full = ui.full_view_size();
    let camera_x = ui
        .login_ui
        .backdrop
        .advance(f64::from(get_frame_time()), full.x, wrap);
    set_camera(&top_left_camera(full.x, full.y));
    draw_game_backdrop(
        assets,
        full.x,
        full.y,
        state.login.background_id,
        0,
        camera_x,
        200.0,
    );
    ui.set_camera();
}

pub(super) fn render_login_screen(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    native_view(ui, assets);
    if ui.login_stage != Some(state.login.stage) {
        ui.login_editor_field = None;
        ui.login_repeat = None;
        ui.login_field = match state.login.stage {
            LoginStage::Credentials => LoginField::Username,
            LoginStage::AccountEditor => LoginField::AccountUsername,
            LoginStage::Registration => LoginField::Registration(state.login.registration_focus),
            LoginStage::Endpoint => LoginField::Endpoint,
            _ => ui.login_field,
        };
        ui.login_stage = Some(state.login.stage);
        ui.login_ui.menu = ScrollState::default();
        if state.login.stage == LoginStage::Registration {
            ui.login_ui.registration = ScrollState::default();
            ui.login_ui.registration_focus = None;
        }
        if state.login.stage == LoginStage::Accounts {
            ui.login_ui.accounts = ScrollState::default();
            ui.login_ui
                .accounts
                .set_offset(state.login.account_scroll as f32 * 30.0);
        }
    }
    draw_login_backdrop(
        ui,
        state,
        assets,
        !matches!(
            state.login.stage,
            LoginStage::ServerList | LoginStage::Options | LoginStage::Endpoint
        ),
    );
    match state.login.stage {
        LoginStage::ServerList | LoginStage::Options => header(ui, Some(assets.zoom_level)),
        LoginStage::Credentials | LoginStage::Endpoint => header(ui, None),
        _ => {}
    }
    if matches!(
        state.login.stage,
        LoginStage::ServerList | LoginStage::Options | LoginStage::Registration
    ) && (state.login.waiting() || state.modal_notice.is_some())
    {
        if state.login.waiting() {
            wait(ui, assets);
        }
        return;
    }
    match state.login.stage {
        LoginStage::ServerList => render_server_menu(ui, state, assets, net),
        LoginStage::Credentials => render_credentials(ui, state, assets, net),
        LoginStage::Servers => render_servers(ui, state, assets, net),
        LoginStage::Options => render_options(ui, state),
        LoginStage::Endpoint => render_endpoint(ui, state, assets, net),
        LoginStage::Registration => render_registration(ui, state, assets, net),
        LoginStage::Accounts => render_accounts(ui, state, assets, net),
        LoginStage::AccountEditor => render_account_editor(ui, state, assets),
        LoginStage::AccountServers => render_account_servers(ui, state, assets),
    }
    if state.login.waiting() {
        wait(ui, assets);
    }
}

fn server_status_orb_row(status: login::ServerStatus) -> f32 {
    // myTexture2dstat.png (7x21 logical, 3 rows): row 0 = gray (offline), row 1 = amber (checking), row 2 = green (online)
    match status {
        login::ServerStatus::Online => 14.0,
        login::ServerStatus::Checking | login::ServerStatus::Unknown => 7.0,
        login::ServerStatus::Offline => 0.0,
    }
}

fn render_server_menu(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let has_account = !state.login.remembered_username.is_empty();
    let has_resume = has_account || !state.login.guest_username.is_empty();
    let mut captions = Vec::new();
    if has_account {
        let caption = format!("Chơi TK: {}", state.login.remembered_username);
        captions.push(if caption.chars().count() > 23 {
            format!("{}...", caption.chars().take(23).collect::<String>())
        } else {
            caption
        });
    }
    if !has_account && has_resume {
        captions.push("Chơi tiếp".to_owned());
    }
    captions.extend([
        "Chơi mới".to_owned(),
        "Đổi tài khoản".to_owned(),
        format!("Máy chủ: {}", login::server_name(state)),
    ]);
    let count = captions.len();
    let layout = TitleLayout::new(ui.view.width, ui.view.height, count);
    let background_enabled = ui
        .input_enabled
        .replace(ui.input_enabled.get() && !ui.login_ui.confirm_clear_data);
    let mut activated = menu_selection(state, count, ui.input_enabled.get());
    if let Some(image) = &ui.login_logo {
        region(
            image,
            Rect::new(0.0, 0.0, image.width(), image.height()),
            layout.logo - vec2(image.width(), image.height()) * 0.5,
        );
    }
    for (index, caption) in captions.iter().enumerate() {
        if button(
            ui,
            layout.button(index),
            caption,
            state.login.selected == index,
        ) {
            activated = Some(index);
        }
    }
    let server_index = usize::from(has_resume) + 2;
    if let Some(image) = assets.game_texture("mainImage/myTexture2dstat") {
        let server_rect = layout.button(server_index);
        let label_w = text_width(ui, &captions[server_index], true).min(server_rect.w - 28.0);
        let status = state
            .login
            .server_status(&state.server_host, state.server_port, net.is_connected());
        let orb_y = server_status_orb_row(status).min((image.height() - 7.0).max(0.0));
        region(
            &image,
            Rect::new(0.0, orb_y, 7.0, 7.0),
            vec2(
                ((ui.view.width - label_w).floor() * 0.5 - 10.0).max(server_rect.x + 6.0),
                server_rect.y + 8.5,
            ),
        );
    }
    // Top-left indicator badge when connected/pointing to Local Test server
    let is_local = state.local_test_mode || login::is_local_endpoint(&state.server_host);
    if is_local && !cfg!(target_arch = "wasm32") {
        let badge_text = format!("TEST LOCAL • {}:{}", state.server_host, state.server_port);
        let badge_w = (text_width(ui, &badge_text, true) + 12.0).clamp(96.0, ui.view.width * 0.65);
        let badge_rect = Rect::new(5.0, 4.0, badge_w, 16.0);
        draw_rectangle(
            badge_rect.x,
            badge_rect.y,
            badge_rect.w,
            badge_rect.h,
            Color::from_rgba(44, 18, 72, 215),
        );
        draw_rectangle_lines(
            badge_rect.x,
            badge_rect.y,
            badge_rect.w,
            badge_rect.h,
            1.0,
            Color::from_rgba(196, 132, 255, 235),
        );
        text_fitted(
            ui,
            &badge_text,
            badge_rect.center().x,
            badge_rect.y + 2.0,
            badge_rect.w - 8.0,
            2,
            true,
            Color::from_rgba(236, 214, 255, 255),
        );
    }

    // Bottom-left 1-click Local Test / Return Online toggle button
    let local_btn_rect = Rect::new(5.0, ui.view.height - 28.0, 86.0, 24.0);
    let local_btn_label = if is_local { "Về Online" } else { "Test Local" };
    let local_btn_clicked = !cfg!(target_arch = "wasm32")
        && button(ui, local_btn_rect, local_btn_label, false);
    let footer_option = Rect::new(ui.view.width * 0.5 - 40.0, ui.view.height - 28.0, 80.0, 24.0);
    let options_rect = if layout.button(count - 1).overlaps(&footer_option) {
        Rect::new(5.0, 26.0, 80.0, 24.0)
    } else {
        footer_option
    };
    let options_clicked = button(ui, options_rect, "Tùy chọn", false);

    // C# ServerListScreen.cs:407-410 & 973-983 ("Xóa dữ liệu" bottom-right link)
    let clear_y = ui.view.height - 15.0;
    let clear_width = text_width(ui, "Xóa dữ liệu", false).max(58.0);
    let clear_rect = Rect::new(
        ui.view.width - clear_width - 8.0,
        clear_y - 3.0,
        clear_width + 6.0,
        16.0,
    );
    let clear_hovered = ui.capture_pointer(clear_rect);
    text(
        ui,
        "Xóa dữ liệu",
        ui.view.width - 2.0 + 1.0,
        clear_y + 1.0,
        1,
        false,
        Color::from_rgba(65, 65, 65, 255),
    );
    text(
        ui,
        "Xóa dữ liệu",
        ui.view.width - 2.0,
        clear_y,
        1,
        false,
        if clear_hovered {
            Color::from_rgba(255, 232, 128, 255)
        } else {
            WHITE_TEXT
        },
    );
    if ui.pointer_tapped(clear_rect) {
        ui.login_ui.confirm_clear_data = true;
    }
    ui.input_enabled.set(background_enabled);
    if local_btn_clicked {
        if is_local {
            login::switch_to_online(state, assets, net);
        } else {
            login::switch_to_local_test(state, assets, net);
        }
        return;
    }
    if options_clicked {
        state.login.open(LoginStage::Options);
        state.login.selected = usize::from(!assets.low_graphics);
        return;
    }
    if ui.login_ui.confirm_clear_data {
        render_clear_data_dialog(ui, state, assets);
        return;
    }
    if let Some(index) = activated {
        if has_account && index == 0 {
            state.username = state.login.remembered_username.clone();
            state.password = state.login.remembered_password.clone();
            connect_account(state, assets, net);
        } else if has_resume && index == 0 {
            let viewport = viewport_pixels();
            login::resume_guest_login(
                state,
                net,
                viewport.x as i32,
                viewport.y as i32,
                assets.zoom_level,
            );
        } else if index == usize::from(has_resume) {
            let viewport = viewport_pixels();
            login::begin_guest_login(
                state,
                net,
                viewport.x as i32,
                viewport.y as i32,
                assets.zoom_level,
            );
        } else if index == usize::from(has_resume) + 1 {
            state.login.open(LoginStage::Credentials);
        } else if index == server_index {
            state.login.open(LoginStage::Servers);
            state.login.selected = login::servers(state)
                .iter()
                .position(|entry| {
                    entry.host == state.server_host && entry.port == state.server_port
                })
                .unwrap_or(0);
        }
    }
}

fn danger_button(ui: &UiController, rect: Rect, label: &str) -> bool {
    let hovered = ui.capture_pointer(rect);
    let pressed = hovered && is_mouse_button_down(MouseButton::Left);
    ui.draw_nro_btn_bg(rect, NroBtnKind::Red, pressed || hovered);
    let logical_size = login_logical_font_size(ui);
    let label_y = rect.y + (rect.h - 2.0 - logical_size) * 0.5;
    text_fitted(
        ui,
        label,
        rect.center().x,
        label_y,
        (rect.w - 10.0).max(20.0),
        2,
        true,
        WHITE_TEXT,
    );
    ui.pointer_tapped(rect)
}

fn render_clear_data_dialog(ui: &mut UiController, state: &mut GameState, assets: &AssetStore) {
    let prompt = "Bạn cần xóa trong trường hợp có lỗi tải dữ liệu. Khi xóa xong, bạn phải tải lại toàn bộ để có thể chơi.";
    let width = (ui.view.width - 24.0).clamp(180.0, 260.0);
    let wrapped = wrap_native_text(prompt, width - 24.0, |value| text_width(ui, value, false));
    let height = (wrapped.len() as f32 * 14.0 + 58.0).max(96.0);
    let rect = Rect::new(
        ((ui.view.width - width) * 0.5).floor(),
        ((ui.view.height - height) * 0.5).floor(),
        width,
        height,
    );
    let screen = ui.full_screen_rect();
    draw_rectangle(
        screen.x,
        screen.y,
        screen.w,
        screen.h,
        Color::from_rgba(0, 0, 0, 120),
    );
    popup(ui, rect);
    for (index, line) in wrapped.iter().enumerate() {
        text(
            ui,
            line,
            rect.center().x,
            rect.y + 12.0 + index as f32 * 14.0,
            2,
            false,
            DARK_TEXT,
        );
    }
    let button_y = rect.bottom() - 32.0;
    let yes_rect = Rect::new(rect.center().x - 76.0, button_y, 70.0, 24.0);
    let no_rect = Rect::new(rect.center().x + 6.0, button_y, 70.0, 24.0);
    if danger_button(ui, yes_rect, "Xóa") {
        if !state.login.offline_preview {
            crate::rms::clear_all_in(assets.cache_root());
            crate::rms::clear_all();
        }
        state.login.remembered_username.clear();
        state.login.remembered_password.clear();
        state.login.guest_username.clear();
        state.login.accounts.clear();
        state.username.clear();
        state.password.clear();
        ui.login_ui.confirm_clear_data = false;
        state.modal_notice = Some("Xin khởi động lại game để cập nhật dữ liệu".to_owned());
    } else if button(ui, no_rect, "Không", false)
        || (ui.input_enabled.get() && is_key_pressed(KeyCode::Escape))
    {
        ui.login_ui.confirm_clear_data = false;
    }
}

fn render_credentials(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let layout = LoginLayout::new(ui.view.width, ui.view.height);
    if !state.login.waiting() && state.modal_notice.is_none() {
        popup(ui, layout.popup);
        if ui.view.height > 160.0 {
            logo(assets, vec2(layout.logo_x, layout.logo_y));
        }
        if ui.input_enabled.get()
            && (is_key_pressed(KeyCode::Tab)
                || is_key_pressed(KeyCode::Down)
                || is_key_pressed(KeyCode::Up))
        {
            ui.login_field = if ui.login_field == LoginField::Password {
                LoginField::Username
            } else {
                LoginField::Password
            };
        }
        if input(
            ui,
            assets,
            layout.account,
            &state.username,
            "Tài khoản",
            ui.login_field == LoginField::Username,
            false,
        ) {
            ui.login_field = LoginField::Username;
            crate::mobile_touch::reopen_os_keyboard(state);
        }
        if input(
            ui,
            assets,
            layout.password,
            &state.password,
            "Mật khẩu",
            ui.login_field == LoginField::Password,
            true,
        ) {
            ui.login_field = LoginField::Password;
            crate::mobile_touch::reopen_os_keyboard(state);
        }
        if ui.input_enabled.get() {
            match ui.login_field {
                LoginField::Password => capture_login_text(ui, &mut state.password, 50, true),
                _ => capture_login_text(ui, &mut state.username, 50, false),
            }
        }
        if button(ui, layout.confirm, "OK", false)
            || (ui.input_enabled.get() && is_key_pressed(KeyCode::Enter))
        {
            connect_account(state, assets, net);
        }
        if button(ui, layout.forgot_password, "Quên M.khẩu", false) {
            state.modal_notice =
                Some("Truy cập trang chủ của máy chủ để lấy lại mật khẩu.".to_owned());
        }
        if ui.input_enabled.get() && is_key_pressed(KeyCode::Escape) {
            state.login.open(LoginStage::ServerList);
        }
    }
}

fn grid_selection(ui: &UiController, state: &mut GameState, grid: ServerGrid) -> Option<usize> {
    if !ui.input_enabled.get() || grid.count == 0 {
        return None;
    }
    state.login.selected = state.login.selected.min(grid.count - 1);
    for (key, direction) in [
        (KeyCode::Left, GridDirection::Left),
        (KeyCode::Right, GridDirection::Right),
        (KeyCode::Up, GridDirection::Up),
        (KeyCode::Down, GridDirection::Down),
    ] {
        if is_key_pressed(key) {
            state.login.selected = grid.navigate(state.login.selected, direction);
            break;
        }
    }
    if is_key_pressed(KeyCode::Tab) {
        state.login.selected = (state.login.selected + 1) % grid.count;
    }
    (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter))
        .then_some(state.login.selected)
}

fn render_servers(
    ui: &UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let entries = login::servers(state);
    let grid = ServerGrid::new(ui.view.width, ui.view.height, entries.len());
    let selected = grid_selection(ui, state, grid);
    for (index, entry) in entries.iter().enumerate() {
        if button(
            ui,
            grid.button(index),
            &entry.name,
            state.login.selected == index,
        ) || selected == Some(index)
        {
            login::select_server(
                state,
                net,
                entry.host.clone(),
                entry.port,
                assets.zoom_level,
            );
            assets.configure_server(&state.server_host, state.server_port);
            state.login.open(LoginStage::ServerList);
            break;
        }
    }
    let is_local = state.local_test_mode || login::is_local_endpoint(&state.server_host);
    let quick_rect = Rect::new(
        ((ui.view.width - 148.0) * 0.5).floor(),
        ui.view.height - 30.0,
        148.0,
        24.0,
    );
    if !cfg!(target_arch = "wasm32") && button(
        ui,
        quick_rect,
        if is_local {
            "Về máy chủ Online"
        } else {
            "Test Local (127.0.0.1)"
        },
        false,
    ) {
        if is_local {
            login::switch_to_online(state, assets, net);
        } else {
            login::switch_to_local_test(state, assets, net);
        }
        return;
    }
    if ui.input_enabled.get() && is_key_pressed(KeyCode::Escape) {
        state.login.open(LoginStage::ServerList);
    }
}

fn render_options(ui: &mut UiController, state: &mut GameState) {
    let captions = [
        "Cấu hình thấp",
        "Cấu hình cao",
        "Auto Manager",
        "Cấu hình máy chủ",
    ];
    let captions = if cfg!(target_arch = "wasm32") {
        &captions[..3]
    } else {
        &captions[..]
    };
    let mut activated = menu_selection(state, captions.len(), ui.input_enabled.get());
    let w = (ui.view.width - 24.0).min(224.0);
    let panel = Rect::new(
        (ui.view.width - w) * 0.5,
        (ui.view.height - 160.0) * 0.5,
        w,
        160.0,
    );
    popup(ui, panel);
    text(ui, "Tùy chọn", panel.center().x, panel.y + 9.0, 2, true, DARK_TEXT);
    for (index, label) in captions.iter().enumerate() {
        let rect = Rect::new(panel.x + 14.0, panel.y + 27.0 + index as f32 * 24.0, w - 28.0, 22.0);
        if button(ui, rect, label, state.login.selected == index) {
            activated = Some(index);
        }
    }
    let back = Rect::new(panel.center().x - 40.0, panel.bottom() - 30.0, 80.0, 24.0);
    if button(ui, back, "Quay lại", false)
        || (ui.input_enabled.get() && is_key_pressed(KeyCode::Escape))
    {
        state.login.open(LoginStage::ServerList);
        return;
    }
    if let Some(index) = activated {
        match index {
            0 | 1 => {
                if !state.login.offline_preview {
                    crate::rms::save_low_graphics(index == 0);
                }
                state.login.open(LoginStage::ServerList);
                state.modal_notice = Some("Xin khởi động lại game để cập nhật dữ liệu".to_owned());
            }
            3 => {
                state.login.endpoint_input.clear();
                state.login.open(LoginStage::Endpoint);
            }
            2 => state.login.open(LoginStage::Accounts),
            _ => state.login.open(LoginStage::ServerList),
        }
    }

}

fn render_endpoint(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let layout = EndpointLayout::new(ui.view.width, ui.view.height);
    input_frame(ui, assets, layout.popup);
    for (index, caption) in lines(ui, "IP:cong (vi du 192.168.1.10:14445)", layout.popup.w)
        .iter()
        .enumerate()
    {
        text(
            ui,
            caption,
            layout.popup.center().x,
            layout.popup.y + 9.0 + index as f32 * 11.0,
            2,
            true,
            FIELD_TEXT,
        );
    }
    if input(
        ui,
        assets,
        layout.input,
        &state.login.endpoint_input,
        "",
        true,
        false,
    ) {
        crate::mobile_touch::reopen_os_keyboard(state);
    }
    if ui.input_enabled.get() {
        ui.login_field = LoginField::Endpoint;
        capture_login_text(ui, &mut state.login.endpoint_input, 255, false);
    }
    if choice_button(
        ui,
        assets,
        vec2(ui.view.width * 0.5, ui.view.height - 14.0),
        "OK",
        false,
    ) || (ui.input_enabled.get() && is_key_pressed(KeyCode::Enter))
    {
        if let Some((host, port)) = login::parse_endpoint(&state.login.endpoint_input) {
            login::select_server(state, net, host, port, assets.zoom_level);
            assets.configure_server(&state.server_host, state.server_port);
            state.server_list_line.clear();
        } else {
            state.modal_notice = Some("Địa chỉ máy chủ không hợp lệ. Nhập IP:cổng.".to_owned());
        }
    }
    if choice_button(ui, assets, vec2(36.0, ui.view.height - 14.0), "Đóng", false)
        || (ui.input_enabled.get() && is_key_pressed(KeyCode::Escape))
    {
        state.login.open(LoginStage::Options);
    }
    if choice_button(
        ui,
        assets,
        vec2(ui.view.width - 36.0, ui.view.height - 14.0),
        "Xóa",
        false,
    ) {
        state.login.endpoint_input.clear();
    }
}

fn render_accounts(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let rect = Rect::new(25.0, 35.0, ui.view.width - 50.0, ui.view.height - 70.0);
    popup(ui, Rect::new(rect.x, rect.y - 5.0, rect.w, rect.h + 5.0));
    let count = state.login.accounts.len();
    if ui
        .login_ui
        .confirm_delete_account
        .is_some_and(|index| index >= count)
    {
        ui.login_ui.confirm_delete_account = None;
    }
    let background_enabled = ui.input_enabled.get();
    let confirming_delete = ui.login_ui.confirm_delete_account.is_some();
    if confirming_delete {
        ui.input_enabled.set(false);
    }
    let activated = (count > 0)
        .then(|| menu_selection(state, count, ui.input_enabled.get()))
        .flatten();
    if ui.input_enabled.get()
        && (is_key_pressed(KeyCode::Up)
            || is_key_pressed(KeyCode::Down)
            || is_key_pressed(KeyCode::Tab))
    {
        let top = state.login.selected as f32 * 30.0;
        if top < ui.login_ui.accounts.offset {
            ui.login_ui.accounts.set_offset(top);
        } else if top + 24.0 > ui.login_ui.accounts.offset + rect.h {
            ui.login_ui.accounts.set_offset(top + 24.0 - rect.h);
        }
    }
    let dragged = ui.login_ui.accounts.is_dragging();
    let input = scroll_input(ui, false);
    let click = ui
        .login_ui
        .accounts
        .update(rect, count as f32 * 30.0, false, input);
    state.login.account_scroll = (ui.login_ui.accounts.offset / 30.0).floor() as usize;
    let mut delete = None;
    let mut login_account = activated;
    clip(ui, Some(rect));
    if count == 0 {
        text(
            ui,
            "Chưa có tài khoản nào được lưu. Nhấn Thêm để lưu.",
            rect.center().x,
            rect.center().y - 6.0,
            2,
            false,
            DARK_TEXT,
        );
    }
    let visible = (rect.h / 30.0).ceil().max(1.0) as usize + 1;
    for index in state.login.account_scroll..(state.login.account_scroll + visible).min(count) {
        let account = &state.login.accounts[index];
        let y = rect.y + index as f32 * 30.0 - ui.login_ui.accounts.offset;
        let row = Rect::new(
            rect.x + 12.0,
            y,
            (rect.w * 0.5 + 24.0).min(rect.w - 170.0).max(64.0),
            24.0,
        );
        account_button(ui, assets, row, "", state.login.selected == index);
        if click.is_some_and(|point| row.contains(point)) {
            state.login.selected = index;
        }
        let caption = format!("TK: {} - {}", account.username, account.server_name);
        let caption_rect = Rect::new(
            row.x + 8.0,
            row.y.max(rect.y),
            row.w - 16.0,
            row.bottom().min(rect.bottom()) - row.y.max(rect.y),
        );
        if caption_rect.h > 0.0 {
            clip(ui, Some(caption_rect));
            text(ui, &caption, row.x + 10.0, row.y + 6.0, 0, true, DARK_TEXT);
            clip(ui, Some(rect));
        }
        // Visually distinguish destructive Delete from Login with red styling + spacing.
        let remove = Rect::new(rect.right() - 146.0, y, 56.0, 24.0);
        let _ = danger_button(ui, remove, "Xóa");
        if click.is_some_and(|point| remove.contains(point)) {
            delete = Some(index);
        }
        let enter = Rect::new(rect.right() - 80.0, y, 68.0, 24.0);
        account_button(ui, assets, enter, "Đăng Nhập", false);
        if click.is_some_and(|point| enter.contains(point)) {
            login_account = Some(index);
        }
    }
    clip(ui, None);
    if let Some(index) = delete {
        ui.login_ui.confirm_delete_account = Some(index);
    } else if let Some(index) = login_account {
        let viewport = viewport_pixels();
        login::login_selected_account(
            state,
            net,
            index,
            viewport.x as i32,
            viewport.y as i32,
            assets.zoom_level,
        );
    }
    let y = ui.view.height - 26.0;
    let enabled = ui.input_enabled.get();
    if dragged {
        ui.input_enabled.set(false);
    }
    if account_button(ui, assets, Rect::new(rect.x, y, 76.0, 24.0), "Thêm", false) {
        login::edit_account(state, None);
    }
    if account_button(
        ui,
        assets,
        Rect::new(ui.view.width * 0.5 - 38.0, y, 76.0, 24.0),
        "Sửa",
        false,
    ) && count > 0
    {
        login::edit_account(state, Some(state.login.selected.min(count - 1)));
    }
    if account_button(
        ui,
        assets,
        Rect::new(rect.right() - 76.0, y, 76.0, 24.0),
        "Trở Lại",
        false,
    ) || (ui.input_enabled.get() && is_key_pressed(KeyCode::Escape))
    {
        ui.login_ui.confirm_delete_account = None;
        state.login.open(LoginStage::ServerList);
    }
    ui.input_enabled.set(enabled);
    if let Some(index) = ui.login_ui.confirm_delete_account {
        // Ignore the opening frame's release event so clicking "Xóa" on a row
        // can never double-trigger the confirmation button underneath the cursor.
        ui.input_enabled.set(background_enabled && confirming_delete);
        render_delete_account_dialog(ui, state, index);
    }
    ui.input_enabled.set(background_enabled);
}

fn render_delete_account_dialog(ui: &mut UiController, state: &mut GameState, index: usize) {
    let Some(account) = state.login.accounts.get(index) else {
        ui.login_ui.confirm_delete_account = None;
        return;
    };
    let prompt = format!(
        "Xóa tài khoản \"{}\" ({}) khỏi danh sách đã lưu?",
        account.username, account.server_name
    );
    let width = (ui.view.width - 24.0).clamp(180.0, 260.0);
    let wrapped = wrap_native_text(&prompt, width - 24.0, |value| text_width(ui, value, false));
    let height = (wrapped.len() as f32 * 14.0 + 58.0).max(90.0);
    let rect = Rect::new(
        ((ui.view.width - width) * 0.5).floor(),
        ((ui.view.height - height) * 0.5).floor(),
        width,
        height,
    );
    let screen = ui.full_screen_rect();
    draw_rectangle(
        screen.x,
        screen.y,
        screen.w,
        screen.h,
        Color::from_rgba(0, 0, 0, 128),
    );
    popup(ui, rect);
    for (line_idx, line) in wrapped.iter().enumerate() {
        text(
            ui,
            line,
            rect.center().x,
            rect.y + 12.0 + line_idx as f32 * 14.0,
            2,
            false,
            DARK_TEXT,
        );
    }
    let button_y = rect.bottom() - 32.0;
    let cancel_rect = Rect::new(rect.center().x - 76.0, button_y, 70.0, 24.0);
    let delete_rect = Rect::new(rect.center().x + 6.0, button_y, 70.0, 24.0);
    if button(ui, cancel_rect, "Hủy", false)
        || (ui.input_enabled.get() && is_key_pressed(KeyCode::Escape))
    {
        ui.login_ui.confirm_delete_account = None;
    } else if danger_button(ui, delete_rect, "Xóa") {
        login::remove_account(state, index);
        ui.login_ui.confirm_delete_account = None;
    }
}

fn render_account_editor(ui: &mut UiController, state: &mut GameState, assets: &mut AssetStore) {
    let layout = AccountEditorLayout::new(ui.view.width, ui.view.height);
    let rect = layout.popup;
    popup(ui, rect);
    if !matches!(
        ui.login_field,
        LoginField::AccountUsername | LoginField::AccountPassword
    ) {
        ui.login_field = LoginField::AccountUsername;
    }
    if ui.input_enabled.get()
        && (is_key_pressed(KeyCode::Tab)
            || is_key_pressed(KeyCode::Up)
            || is_key_pressed(KeyCode::Down))
    {
        ui.login_field = if ui.login_field == LoginField::AccountUsername {
            LoginField::AccountPassword
        } else {
            LoginField::AccountUsername
        };
    }
    if input(
        ui,
        assets,
        layout.username,
        &state.login.account_draft.username,
        "Tài Khoản",
        ui.login_field == LoginField::AccountUsername,
        false,
    ) {
        ui.login_field = LoginField::AccountUsername;
        crate::mobile_touch::reopen_os_keyboard(state);
    }
    if input(
        ui,
        assets,
        layout.password,
        &state.login.account_draft.password,
        "Mật Khẩu",
        ui.login_field == LoginField::AccountPassword,
        true,
    ) {
        ui.login_field = LoginField::AccountPassword;
        crate::mobile_touch::reopen_os_keyboard(state);
    }
    logo(assets, vec2(ui.view.width * 0.5, rect.y + 10.0));
    if ui.input_enabled.get() {
        if ui.login_field == LoginField::AccountUsername {
            capture_login_text(ui, &mut state.login.account_draft.username, 50, false);
        } else {
            capture_login_text(ui, &mut state.login.account_draft.password, 50, true);
        }
    }
    if account_button(
        ui,
        assets,
        layout.server,
        &state.login.account_draft.server_name,
        false,
    ) {
        state.login.open(LoginStage::AccountServers);
        state.login.selected = login::servers(state)
            .iter()
            .position(|entry| {
                entry.host == state.login.account_draft.host
                    && entry.port == state.login.account_draft.port
            })
            .unwrap_or(0);
    }
    if account_button(ui, assets, layout.confirm, "OK", false)
        || (ui.input_enabled.get() && is_key_pressed(KeyCode::Enter))
    {
        login::save_account_draft(state);
    }
    if account_button(ui, assets, layout.back, "Trở Lại", false)
        || (ui.input_enabled.get() && is_key_pressed(KeyCode::Escape))
    {
        state.login.stage = LoginStage::Accounts;
    }
}

fn render_account_servers(ui: &UiController, state: &mut GameState, assets: &mut AssetStore) {
    let entries = login::servers(state);
    let grid = ServerGrid::accounts(ui.view.width, ui.view.height, entries.len());
    let selected = grid_selection(ui, state, grid);
    for (index, entry) in entries.iter().enumerate() {
        if account_button(
            ui,
            assets,
            grid.button(index),
            &entry.name,
            state.login.selected == index,
        ) || selected == Some(index)
        {
            state.login.account_draft.server_name = entry.name.clone();
            state.login.account_draft.host = entry.host.clone();
            state.login.account_draft.port = entry.port;
            state.login.stage = LoginStage::AccountEditor;
            break;
        }
    }
    if account_button(
        ui,
        assets,
        Rect::new(ui.view.width - 101.0, ui.view.height - 26.0, 76.0, 24.0),
        "Trở Lại",
        false,
    ) || (ui.input_enabled.get() && is_key_pressed(KeyCode::Escape))
    {
        state.login.stage = LoginStage::AccountEditor;
    }
}

fn render_registration(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let width = (ui.view.width - 24.0).min(270.0);
    let height = (ui.view.height - 12.0).min(320.0);
    let panel = Rect::new(
        (ui.view.width - width) * 0.5,
        (ui.view.height - height) * 0.5,
        width,
        height,
    );
    let body = Rect::new(panel.x + 12.0, panel.y + 38.0, panel.w - 24.0, panel.h - 76.0);
    let field_step = 36.0;
    let date_w = (body.w - 2.0 * 6.0) / 3.0;
    let fields = [
        (7, "Tài khoản (trên 5 ký tự)", 0, 0.0, body.w),
        (8, "Mật khẩu", 1, 0.0, body.w),
        (0, "Ngày sinh", 2, 0.0, date_w),
        (1, "Tháng sinh", 2, date_w + 6.0, date_w),
        (2, "Năm sinh", 2, (date_w + 6.0) * 2.0, date_w),
        (3, "Địa chỉ đăng ký thường trú", 3, 0.0, body.w),
        (4, "Số CMND hoặc hộ chiếu", 4, 0.0, body.w),
        (5, "Ngày cấp", 5, 0.0, body.w),
        (6, "Nơi cấp", 6, 0.0, body.w),
    ];
    let enabled = ui.input_enabled.get();
    if enabled && is_key_pressed(KeyCode::Tab) {
        let position = fields
            .iter()
            .position(|(index, ..)| *index == state.login.registration_focus)
            .unwrap_or(0);
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        let step = if shift { fields.len() - 1 } else { 1 };
        state.login.registration_focus = fields[(position + step) % fields.len()].0;
    }
    let content_h = 7.0 * field_step;
    let focus = state.login.registration_focus;
    if ui.login_ui.registration_focus != Some((focus, body.h)) {
        if let Some((_, _, row, _, _)) = fields.iter().find(|(index, ..)| *index == focus) {
            ui.login_ui.registration.reveal(*row as f32 * field_step, field_step, body.h, content_h);
        }
        ui.login_ui.registration_focus = Some((focus, body.h));
    }
    let pointer = scroll_input(ui, false);
    ui.login_ui.registration.update(body, content_h, false, pointer);
    let offset = ui.login_ui.registration.offset;
    popup(ui, panel);
    text(ui, "Đăng ký", panel.center().x, panel.y + 6.0, 2, true, DARK_TEXT);
    text_fitted(
        ui,
        "Dưới 18 tuổi chỉ có thể chơi 180 phút mỗi ngày",
        panel.center().x,
        panel.y + 20.0,
        panel.w - 20.0,
        2,
        false,
        DARK_TEXT,
    );
    clip(ui, Some(body));
    for (index, label, row, x, w) in fields {
        let x = body.x + x;
        let y = body.y + row as f32 * field_step - offset;
        if y + field_step <= body.y || y >= body.bottom() {
            continue;
        }
        text(ui, label, x + 2.0, y, 0, true, DARK_TEXT);
        let rect = Rect::new(x, y + 12.0, w, FIELD_HEIGHT);
        ui.input_enabled.set(enabled && body.contains(ui.pointer()));
        let clicked = input(
            ui,
            assets,
            rect,
            &state.login.registration[index],
            "",
            index == state.login.registration_focus,
            index == 8,
        );
        ui.input_enabled.set(enabled);
        if clicked {
            state.login.registration_focus = index;
            crate::mobile_touch::reopen_os_keyboard(state);
        }
    }
    clip(ui, None);
    super::legacy_panels::scrollbar(ui, body, offset, content_h, 1.0);
    if enabled {
        ui.login_field = LoginField::Registration(state.login.registration_focus);
        capture_login_text(
            ui,
            &mut state.login.registration[state.login.registration_focus],
            100,
            state.login.registration_focus == 8,
        );
    }
    let buttons_y = panel.bottom() - 30.0;
    let close = Rect::new(panel.center().x - 85.0, buttons_y, 80.0, 24.0);
    let submit = Rect::new(panel.center().x + 5.0, buttons_y, 80.0, 24.0);
    if button(ui, close, "Quay lại", false) || (enabled && is_key_pressed(KeyCode::Escape)) {
        net.close();
        state.login.open(LoginStage::ServerList);
    } else if button(ui, submit, "Đăng ký", false)
        || (enabled && is_key_pressed(KeyCode::Enter))
    {
        let viewport = viewport_pixels();
        login::submit_registration(state, net, viewport.x as i32, viewport.y as i32, assets.zoom_level);
    }
}

fn focus_arrow(assets: &mut AssetStore, center: Vec2, transform: u8) {
    if let Some(image) = assets.game_texture("mainImage/myTexture2darrow3") {
        let zoom = f32::from(image.zoom);
        let (rotation, flip_x, flip_y) = crate::combat::transform_to_rotation_and_flips(transform);
        draw_texture_ex(
            &image.texture,
            center.x - 6.5,
            center.y - 8.0,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(0.0, 0.0, 13.0 * zoom, 16.0 * zoom)),
                dest_size: Some(vec2(13.0, 16.0)),
                rotation,
                flip_x,
                flip_y,
                ..Default::default()
            },
        );
    }
}

pub(super) fn render_create_char_screen(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let definitions = (state.bg_item_defs.len(), state.tile_sets.len());
    if ui.login_stage.is_some() || ui.creation_definitions != definitions {
        ui.creation_scenes = std::array::from_fn(|_| None);
        ui.creation_definitions = definitions;
    }
    ui.login_stage = None;
    native_view(ui, assets);
    let gender = state.new_char_gender.clamp(0, 2) as usize;
    let hair = state.new_char_hair.clamp(0, 2) as usize;
    if ui.creation_scenes[gender].is_none() {
        ui.creation_scenes[gender] = Some(login::load_creation_scene(assets, state, gender));
    }
    let scene = ui.creation_scenes[gender].as_ref().unwrap();
    let full = ui.full_view_size();
    let camera = login::creation_camera(scene, full.x, full.y);
    set_camera(&top_left_camera(full.x, full.y));
    draw_game_backdrop(
        assets,
        full.x,
        full.y,
        scene.bg_id,
        0,
        camera.x,
        camera.y,
    );
    draw_scene_bg_items(scene, assets, net, &[1], camera);
    draw_scene_tiles(
        scene,
        assets,
        camera,
        full.x,
        full.y,
        state.tick,
    );
    let character = vec2(168.0, 395.0) - camera;
    if let Some(shadow) = assets.game_texture("mainImage/myTexture2dbong") {
        region(
            &shadow,
            Rect::new(0.0, 0.0, shadow.width(), shadow.height()),
            character - vec2(shadow.width() * 0.5, shadow.height() * 0.5).floor(),
        );
    }
    draw_character_sprite(
        ui,
        assets,
        net,
        character.x,
        character.y,
        1,
        usize::from((get_time() * 100.0) as u64 % 31 % 15 >= 5),
        i16::from(HAIR_IDS[gender][hair]),
        DEFAULT_BODIES[gender],
        DEFAULT_LEGS[gender],
        "",
        WHITE,
    );
    draw_scene_bg_items(
        ui.creation_scenes[gender].as_ref().unwrap(),
        assets,
        net,
        &[3],
        camera,
    );
    ui.set_camera();
    let layout = CreationLayout::new(ui.view.width, ui.view.height);
    if let Some(rect) = layout.popup {
        creation_frame(ui, assets, rect);
    }
    if input(
        ui,
        assets,
        layout.name,
        &state.new_char_name,
        "Tên nhân vật",
        state.login.selected == 0,
        false,
    ) {
        state.login.selected = 0;
        ui.login_field = LoginField::NewCharName;
        crate::mobile_touch::reopen_os_keyboard(state);
    }
    if ui.input_enabled.get() && is_key_pressed(KeyCode::Tab) {
        state.login.selected = (state.login.selected + 1) % 3;
    }
    if ui.input_enabled.get() && is_key_pressed(KeyCode::Up) {
        state.login.selected = (state.login.selected + 2) % 3;
    }
    if ui.input_enabled.get() && is_key_pressed(KeyCode::Down) {
        state.login.selected = (state.login.selected + 1) % 3;
    }
    if state.login.selected == 0 {
        ui.login_field = LoginField::NewCharName;
        if ui.input_enabled.get() {
            capture_login_text(ui, &mut state.new_char_name, 15, false);
        }
    } else if ui.input_enabled.get() {
        let change =
            i8::from(is_key_pressed(KeyCode::Right)) - i8::from(is_key_pressed(KeyCode::Left));
        if state.login.selected == 1 {
            state.new_char_gender = (state.new_char_gender + change).rem_euclid(3);
        } else {
            state.new_char_hair = (state.new_char_hair + change).rem_euclid(3);
        }
    }
    let gender_names = ["Trái đất", "Namếc", "Xayda"];
    let hair_names = [
        ["Gohan", "Krillin", "Yamcha"],
        ["Ốc tiêu", "Pocollo", "Kami"],
        ["Cađic", "Rađic", "Kakalot"],
    ];
    if let Some(rect) = layout.popup {
        draw_character_sprite(
            ui,
            assets,
            net,
            ui.view.width * 0.5,
            rect.y + 60.0 + layout.row_height * 3.0,
            1,
            0,
            i16::from(HAIR_IDS[gender][hair]),
            DEFAULT_BODIES[gender],
            DEFAULT_LEGS[gender],
            "",
            WHITE,
        );
        for (index, label) in ["", "Dân tộc: ", "Tóc: "].iter().enumerate() {
            let y = rect.y + 30.0 + index as f32 * layout.row_height;
            text(ui, label, rect.x + 20.0, y, 0, true, DARK_TEXT);
            if state.login.selected == index {
                let offset = f32::from(state.tick % 7 > 3);
                focus_arrow(assets, vec2(rect.x + 10.0 + offset, y + 5.0), 2);
                focus_arrow(assets, vec2(rect.right() - 10.0 - offset, y + 5.0), 0);
            }
            if index > 0
                && ui.pointer_tapped(Rect::new(rect.x, y - 5.0, rect.w, 20.0))
            {
                state.login.selected = index;
                let change = if ui.pointer().x < rect.center().x {
                    -1
                } else {
                    1
                };
                if index == 1 {
                    state.new_char_gender = (state.new_char_gender + change).rem_euclid(3);
                } else {
                    state.new_char_hair = (state.new_char_hair + change).rem_euclid(3);
                }
            }
        }
        text(
            ui,
            gender_names[gender],
            rect.x + 70.0,
            layout.gender_y,
            0,
            true,
            DARK_TEXT,
        );
        text(
            ui,
            hair_names[gender][hair],
            rect.x + 55.0,
            layout.hair_y,
            0,
            true,
            DARK_TEXT,
        );
    } else {
        for (row, labels) in [gender_names, hair_names[gender]].iter().enumerate() {
            let hair_row = row == 1;
            let selected = if hair_row { hair } else { gender };
            for (index, label) in labels.iter().enumerate() {
                let center = layout.choice(index, hair_row);
                if index == selected && state.login.selected == row + 1 {
                    focus_arrow(
                        assets,
                        center - vec2(0.0, 20.0 - f32::from(state.tick % 7 > 3)),
                        4,
                    );
                }
                if choice_button(ui, assets, center, label, index == selected) {
                    if hair_row {
                        state.new_char_hair = index as i8;
                    } else {
                        state.new_char_gender = index as i8;
                    }
                    state.login.selected = row + 1;
                }
            }
        }
    }
    let server_caption = format!("Máy chủ {}", login::server_name(state));
    text(ui, &server_caption, 6.0, 6.0, 0, true, DARK_TEXT);
    text(ui, &server_caption, 5.0, 5.0, 0, true, WHITE);
    if softkey(ui, assets, layout.create, "Tạo mới")
        || (ui.input_enabled.get() && is_key_pressed(KeyCode::Enter))
    {
        login::begin_character_creation(state, net);
    }
    if softkey(ui, assets, layout.back, "Quay lại")
        || (ui.input_enabled.get() && is_key_pressed(KeyCode::Escape))
    {
        net.close();
        state.screen = ScreenMode::Login;
        state.login.open(LoginStage::ServerList);
    }
    if state.login.waiting() {
        wait(ui, assets);
    }
}

fn wait(ui: &UiController, assets: &mut AssetStore) {
    wait_message(ui, assets, "Xin chờ");
}

pub(super) fn render_loading_screen(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    _net: &mut NetworkSession,
) {
    native_view(ui, assets);
    draw_login_backdrop(ui, state, assets, true);
    wait(ui, assets);
}

pub(super) fn render_notice(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    notice: &str,
) {
    if ui.login_ui.notice_text != notice {
        ui.login_ui.notice_text = notice.to_owned();
        ui.login_ui.notice = ScrollState::default();
    }
    let lines = lines(ui, notice, MessageLayout::wrap_width(ui.view.width));
    let layout = MessageLayout::new(ui.view.width, ui.view.height, lines.len(), 11.0);
    message_frame(ui, assets, layout.popup);
    let input = scroll_input(ui, false);
    let dragged = ui.login_ui.notice.is_dragging();
    ui.login_ui
        .notice
        .update(layout.content, layout.content_height, false, input);
    if ui.input_enabled.get() {
        let change = if is_key_pressed(KeyCode::PageDown) {
            layout.content.h
        } else if is_key_pressed(KeyCode::PageUp) {
            -layout.content.h
        } else {
            0.0
        };
        if change != 0.0 {
            ui.login_ui.notice.set_offset(
                (ui.login_ui.notice.offset + change)
                    .clamp(0.0, (layout.content_height - layout.content.h).max(0.0)),
            );
        }
    }
    clip(ui, Some(layout.content));
    for (index, line) in lines.iter().enumerate() {
        text(
            ui,
            line,
            layout.popup.center().x,
            layout.content.y + index as f32 * 11.0 - ui.login_ui.notice.offset,
            2,
            true,
            DARK_TEXT,
        );
    }
    clip(ui, None);
    let clicked = button(ui, layout.confirm, "OK", false);
    if (!dragged && clicked)
        || (ui.input_enabled.get()
            && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Escape)))
    {
        state.modal_notice = None;
        ui.login_ui.notice_text.clear();
        crate::login::cancel_auto_reconnect(state);
    }
}

#[cfg(test)]
mod resource_screen_tests {
    use super::*;
    use crate::resources::ResourcePhase;

    #[test]
    fn resource_loading_caption_always_displays_percentage() {
        assert_eq!(
            resource_loading_caption(ResourcePhase::Checking, 0),
            "Đang kiểm tra dữ liệu... 0%"
        );
        assert_eq!(
            resource_loading_caption(ResourcePhase::AwaitingSize, 0),
            "Đang chuẩn bị dữ liệu... 0%"
        );
        assert_eq!(
            resource_loading_caption(ResourcePhase::Downloading, 47),
            "Đang tải dữ liệu... 47%"
        );
        assert_eq!(
            resource_loading_caption(ResourcePhase::Downloading, 140),
            "Đang tải dữ liệu... 100%"
        );
    }

    #[test]
    fn server_status_orb_row_maps_online_to_green_row() {
        assert_eq!(server_status_orb_row(login::ServerStatus::Offline), 0.0);
        assert_eq!(server_status_orb_row(login::ServerStatus::Unknown), 7.0);
        assert_eq!(server_status_orb_row(login::ServerStatus::Checking), 7.0);
        assert_eq!(server_status_orb_row(login::ServerStatus::Online), 14.0);
    }
}
