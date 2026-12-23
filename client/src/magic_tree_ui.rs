use super::*;

fn popup_bounds(center: Vec2, image_height: f32, caption_width: f32) -> Rect {
    let width = ((caption_width + 12.0) / 10.0).ceil() * 10.0;
    Rect::new(
        center.x - width * 0.5 + 2.0,
        center.y - image_height - 70.0,
        width,
        40.0,
    )
}

fn geometry(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
) -> Option<(Vec2, Vec2, Rect)> {
    if !crate::magic_tree::visible(state) {
        return None;
    }
    let tree = state.magic_tree.as_ref()?;
    let npc = state.map.npcs.iter().find(|npc| npc.template_id == 4)?;
    let image = assets.get_or_load_small_image(tree.icon_id)?;
    let lines = tree.popup_lines(crate::clock::Instant::now());
    let density = ui.text_density.get();
    let font = ui.legacy_fonts[1]
        .as_ref()
        .map(|(font, _)| font)
        .or(ui.font.as_ref());
    let _ = density;
    let max_width = lines
        .iter()
        .map(|line| measure_text(line, font, FONT_RASTER_PX, ui.ui_font_scale(9.5, true)).width)
        .fold(0.0_f32, f32::max);
    let center = vec2(f32::from(npc.x), f32::from(npc.y));
    let popup = popup_bounds(center, image.height, max_width);
    Some((center, vec2(image.width, image.height), popup))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_popup_keeps_reference_size_and_clearance() {
        let bounds = popup_bounds(vec2(323.0, 198.0), 39.0, 70.0);
        assert_eq!(bounds, Rect::new(280.0, 89.0, 90.0, 40.0));
    }

    #[test]
    fn tree_popup_expands_for_longer_server_captions() {
        let bounds = popup_bounds(vec2(323.0, 198.0), 39.0, 102.0);
        assert_eq!(bounds.w, 120.0);
        assert_eq!(bounds.h, 40.0);
        assert_eq!(bounds.center().x, 325.0);
    }
}

pub(super) fn hit_test(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    point: Vec2,
) -> bool {
    geometry(ui, state, assets).is_some_and(|(center, size, popup)| {
        popup.contains(point)
            || Rect::new(center.x - size.x * 0.5, center.y - size.y, size.x, size.y).contains(point)
    })
}

pub(super) fn activate(state: &mut GameState, net: &mut NetworkSession) {
    if let Some(index) = state
        .map
        .npcs
        .iter()
        .find(|npc| npc.template_id == 4)
        .map(|npc| npc.index)
    {
        state.target = Default::default();
        state.target.npc_index = Some(index);
        interact_primary_target(state, net);
    }
}

pub(super) fn draw(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    if !crate::magic_tree::visible(state) {
        return;
    }
    let Some(tree) = state.magic_tree.as_ref() else {
        return;
    };
    let Some(npc) = state.map.npcs.iter().find(|npc| npc.template_id == 4) else {
        return;
    };
    let Some(image) = assets.get_or_load_small_image(tree.icon_id) else {
        if assets.take_missing_icon_request(i32::from(tree.icon_id)) {
            net.send(build_request_icon(i32::from(tree.icon_id)));
        }
        return;
    };
    let lines = tree.popup_lines(crate::clock::Instant::now());
    let font = ui.legacy_fonts[1]
        .as_ref()
        .map(|(font, _)| font)
        .or(ui.font.as_ref());
    let max_width = lines
        .iter()
        .map(|line| measure_text(line, font, FONT_RASTER_PX, ui.ui_font_scale(9.5, true)).width)
        .fold(0.0_f32, f32::max);
    let center = vec2(f32::from(npc.x), f32::from(npc.y));
    let size = vec2(image.width, image.height);
    let popup = popup_bounds(center, size.y, max_width);
    let camera = vec2(state.camera_x, state.camera_y);
    let origin = snap_to_pixel(center - camera, ui.text_density.get());
    draw_texture_ex(
        &image.texture,
        origin.x - size.x * 0.5,
        origin.y - size.y,
        WHITE,
        DrawTextureParams {
            source: Some(image.source),
            dest_size: Some(size),
            ..Default::default()
        },
    );
    if let Some(seed) = assets.game_texture("mainImage/myTexture2dhatdau") {
        for (offset_x, offset_y) in tree
            .pea_positions
            .iter()
            .take(tree.current_peas.max(0) as usize)
        {
            let position = snap_to_pixel(
                origin - vec2(size.x * 0.5, size.y)
                    + vec2(f32::from(*offset_x), f32::from(*offset_y)),
                ui.text_density.get(),
            );
            draw_texture_ex(
                &seed.texture,
                position.x,
                position.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(
                        vec2(seed.texture.width(), seed.texture.height()) / f32::from(seed.zoom),
                    ),
                    ..Default::default()
                },
            );
        }
    }
    let focused = state.target.npc_index == Some(npc.index);
    let name_top = origin.y - size.y - if focused { 20.0 } else { 17.0 };
    hud_ui::text(
        ui,
        &tree.name,
        vec2(origin.x, name_top + 0.5),
        9.5,
        GRAY,
        true,
    );
    hud_ui::text(ui, &tree.name, vec2(origin.x, name_top), 9.5, WHITE, true);
    if focused {
        draw_focus_arrow(assets, origin.x, origin.y - size.y - 1.0);
    }
    let position = snap_to_pixel(popup.point() - camera, ui.text_density.get());
    draw_rectangle(
        position.x,
        position.y,
        popup.w,
        popup.h,
        Color::from_rgba(0, 0, 0, 128),
    );
    let middle = position.x + popup.w * 0.5;
    draw_triangle(
        vec2(middle - 4.0, position.y + popup.h),
        vec2(middle + 4.0, position.y + popup.h),
        vec2(middle, position.y + popup.h + 5.0),
        Color::from_rgba(210, 210, 210, 200),
    );
    for (line, caption) in lines.iter().enumerate() {
        hud_ui::text(
            ui,
            caption,
            vec2(middle, position.y + 8.0 + line as f32 * 12.0),
            9.5,
            WHITE,
            true,
        );
    }
}
