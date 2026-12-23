use super::*;
use crate::state::Waypoint;

fn tutorial_allows_signs(state: &GameState) -> bool {
    state
        .task
        .as_ref()
        .is_none_or(|task| task.task_id != 0 || task.index == 1 || task.index >= 6)
}

fn say_width(waypoint: &Waypoint) -> f32 {
    if waypoint.name.chars().count() < 10 {
        60.0
    } else {
        100.0
    }
}

fn popup_bounds(map: &MapState, waypoint: &Waypoint, line_count: usize) -> Rect {
    let middle_x = ((i32::from(waypoint.min_x) + i32::from(waypoint.max_x)) / 2) as f32;
    let min_y = f32::from(waypoint.min_y);
    let (anchor_x, anchor_y) = if crate::map_transition::is_air_map(map.map_id) || map.map_id == 47
    {
        (
            middle_x,
            f32::from(waypoint.max_y) - if waypoint.min_x <= 100 { 48.0 } else { 24.0 },
        )
    } else if !waypoint.is_enter && !waypoint.is_offline {
        (f32::from(waypoint.min_x), min_y - 24.0)
    } else if matches!(map.map_id, 39..=41) {
        (f32::from(waypoint.min_x), min_y - 16.0)
    } else {
        (
            middle_x,
            min_y - if waypoint.min_y == 0 { -32.0 } else { 16.0 },
        )
    };
    let width = ((say_width(waypoint) + 2.0) / 10.0).ceil() * 10.0;
    let height = (((line_count + 1) as f32 * 12.0 + 1.0) / 10.0).ceil() * 10.0;
    let mut left = anchor_x - say_width(waypoint) * 0.5 - 1.0;
    let map_width = map.pixel_width() as f32;
    if (0.0..=24.0).contains(&anchor_x) {
        left += width * 0.5 + 30.0;
    }
    if (map_width - 24.0..=map_width).contains(&anchor_x) {
        left -= width * 0.5 + 6.0;
    }
    if left <= 30.0 {
        left += ((30.0 - left) / 2.0).floor() * 2.0 + 2.0;
    }
    let overflow = left + width - (map_width - 30.0);
    if overflow >= 0.0 {
        left -= (overflow / 2.0).floor() * 2.0 + 2.0;
    }
    Rect::new(
        left,
        anchor_y - 18.0 - line_count as f32 * 12.0,
        width,
        height,
    )
}

fn label_lines(ui: &UiController, waypoint: &Waypoint, density: f32) -> Vec<String> {
    let font = ui.legacy_fonts[1]
        .as_ref()
        .map(|(font, _)| font)
        .or(ui.font.as_ref());
    let scale = ui.ui_font_scale(9.5, true);
    let _ = density;
    let mut result = Vec::new();
    let mut line = String::new();
    for word in waypoint.name.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty()
            && measure_text(&candidate, font, FONT_RASTER_PX, scale).width
                > say_width(waypoint) - 10.0
        {
            result.push(std::mem::take(&mut line));
            line.push_str(word);
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        result.push(line);
    }
    result
}

fn popup_visible(state: &GameState, bounds: Rect, view: Rect) -> bool {
    tutorial_allows_signs(state)
        && bounds.overlaps(&view)
        && (state.task.as_ref().is_some_and(|task| task.task_id == 0)
            || (bounds.center().x - f32::from(state.player.x)).abs() <= 100.0)
}

fn viewport(state: &GameState, scale: f32) -> Rect {
    let size = viewport_pixels() / scale;
    Rect::new(state.camera_x, state.camera_y, size.x, size.y)
}

pub(super) fn hit_test(
    ui: &UiController,
    state: &GameState,
    point: Vec2,
    scale: f32,
) -> Option<usize> {
    let view = viewport(state, scale);
    state
        .map
        .waypoints
        .iter()
        .enumerate()
        .find_map(|(index, waypoint)| {
            let bounds = popup_bounds(&state.map, waypoint, label_lines(ui, waypoint, scale).len());
            (popup_visible(state, bounds, view) && bounds.contains(point)).then_some(index)
        })
}

pub(super) fn activate(state: &mut GameState, net: &mut NetworkSession, index: usize) {
    if let Some(waypoint) = state.map.waypoints.get(index).cloned() {
        state.target = Default::default();
        state.target.waypoint_index = Some(index);
        enter_waypoint(state, net, &waypoint);
    }
}

fn arrow(map: &MapState, waypoint: &Waypoint, bounce: f32) -> (Vec2, f32) {
    let middle_x = (f32::from(waypoint.min_x) + f32::from(waypoint.max_x)) * 0.5;
    if waypoint.min_y == 0 || i32::from(waypoint.max_y) >= map.pixel_height() - 24 {
        if i32::from(waypoint.max_y) <= map.pixel_height() / 2 {
            (
                vec2(
                    middle_x,
                    (f32::from(waypoint.min_y) + f32::from(waypoint.max_y)) * 0.5 + bounce,
                ),
                -std::f32::consts::FRAC_PI_2,
            )
        } else {
            (
                vec2(middle_x, f32::from(waypoint.min_y) - 12.0 - bounce),
                std::f32::consts::FRAC_PI_2,
            )
        }
    } else if (0..24).contains(&waypoint.min_x) {
        (
            vec2(
                f32::from(waypoint.max_x) + 12.0 + bounce,
                f32::from(waypoint.max_y) - 32.0,
            ),
            std::f32::consts::PI,
        )
    } else if i32::from(waypoint.min_x) >= map.pixel_width() - 48 {
        (
            vec2(
                f32::from(waypoint.min_x) - 12.0 - bounce,
                f32::from(waypoint.max_y) - 32.0,
            ),
            0.0,
        )
    } else {
        (
            vec2(middle_x, f32::from(waypoint.max_y) - 48.0 - bounce),
            std::f32::consts::FRAC_PI_2,
        )
    }
}

fn arrow_below_popup(center: Vec2, popup: Rect) -> Vec2 {
    let arrow_bounds = Rect::new(center.x - 8.0, center.y - 8.0, 16.0, 16.0);
    let popup_with_pointer = Rect::new(popup.x, popup.y, popup.w, popup.h + 5.0);
    if arrow_bounds.overlaps(&popup_with_pointer) {
        vec2(center.x, popup_with_pointer.bottom() + 10.0)
    } else {
        center
    }
}

pub(super) fn draw(ui: &UiController, state: &GameState, assets: &mut AssetStore) {
    if !tutorial_allows_signs(state) {
        return;
    }
    let density = ui.text_density.get();
    let view = viewport(state, density);
    let camera = vec2(state.camera_x, state.camera_y);
    let font = ui.legacy_fonts[1]
        .as_ref()
        .map(|(font, _)| font)
        .or(ui.font.as_ref());
    let scale = ui.ui_font_scale(9.5, true);
    let baseline = ui.font_baseline(true, scale);
    let show_tutorial_arrow = state.task.as_ref().is_some_and(|task| task.task_id == 0);
    let arrow_image = show_tutorial_arrow
        .then(|| assets.game_texture("mainImage/myTexture2darrow3"))
        .flatten();
    for (index, waypoint) in state.map.waypoints.iter().enumerate() {
        let approx_x = (f32::from(waypoint.min_x) + f32::from(waypoint.max_x)) * 0.5;
        let near_player =
            show_tutorial_arrow || (approx_x - f32::from(state.player.x)).abs() <= 260.0;
        let (visible, bounds) = if near_player {
            let lines = label_lines(ui, waypoint, density);
            let bounds = popup_bounds(&state.map, waypoint, lines.len());
            let visible = popup_visible(state, bounds, view);
            if visible {
                let position = snap_to_pixel(bounds.point() - camera, density);
                let selected = state.target.waypoint_index == Some(index);
                draw_rectangle(
                    position.x,
                    position.y,
                    bounds.w,
                    bounds.h,
                    if selected {
                        Color::from_rgba(255, 255, 255, 230)
                    } else {
                        Color::from_rgba(0, 0, 0, 128)
                    },
                );
                let center_x = position.x + bounds.w * 0.5;
                draw_triangle(
                    vec2(center_x - 4.0, position.y + bounds.h),
                    vec2(center_x + 4.0, position.y + bounds.h),
                    vec2(center_x, position.y + bounds.h + 5.0),
                    Color::from_rgba(210, 210, 210, 200),
                );
                for (line, value) in lines.iter().enumerate() {
                    let metrics = measure_text(value, font, FONT_RASTER_PX, scale);
                    let point = snap_to_pixel(
                        vec2(
                            center_x - metrics.width * 0.5,
                            position.y
                                + (bounds.h - lines.len() as f32 * 12.0) * 0.5
                                + line as f32 * 12.0
                                + baseline,
                        ),
                        density,
                    );
                    draw_text_ex(
                        value,
                        point.x,
                        point.y,
                        TextParams {
                            font,
                            font_size: FONT_RASTER_PX,
                            font_scale: scale,
                            color: if selected {
                                Color::from_rgba(0, 85, 37, 255)
                            } else {
                                WHITE
                            },
                            ..Default::default()
                        },
                    );
                }
            }
            (visible, bounds)
        } else {
            (false, Rect::default())
        };
        if show_tutorial_arrow && let Some(image) = &arrow_image {
            let (center, rotation) = arrow(
                &state.map,
                waypoint,
                ((state.simulation_tick / 2) % 4) as f32,
            );
            let center = if visible {
                arrow_below_popup(center, bounds)
            } else {
                center
            };
            let position = snap_to_pixel(center - camera - vec2(6.5, 8.0), density);
            draw_texture_ex(
                &image.texture,
                position.x,
                position.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(13.0, 16.0)),
                    rotation,
                    ..Default::default()
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> (GameState, Waypoint) {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.map.map_id = 7;
        state.map.tmw = 40;
        state.map.tmh = 20;
        let gate = Waypoint {
            min_x: 360,
            max_x: 400,
            min_y: 216,
            max_y: 240,
            is_enter: true,
            name: "Nhà Moori".to_owned(),
            ..Default::default()
        };
        state.player.x = 380;
        state.player.y = 240;
        state.map.waypoints.push(gate.clone());
        (state, gate)
    }

    #[test]
    fn directional_arrows_do_not_obscure_visible_gate_labels() {
        let (state, gate) = scene();
        let bounds = popup_bounds(&state.map, &gate, 1);
        for bounce in 0..4 {
            let (native_center, _) = arrow(&state.map, &gate, bounce as f32);
            let center = arrow_below_popup(native_center, bounds);
            assert_eq!(center.x, native_center.x);
            assert!(center.y - 8.0 > bounds.bottom() + 5.0);
        }
        let side_center = vec2(bounds.x - 20.0, bounds.center().y);
        assert_eq!(arrow_below_popup(side_center, bounds), side_center);
        let below_center = vec2(bounds.center().x, bounds.bottom() + 40.0);
        assert_eq!(arrow_below_popup(below_center, bounds), below_center);
    }

    #[test]
    fn signs_match_native_popup_size_and_are_clickable_above_the_gate() {
        let (state, gate) = scene();
        let bounds = popup_bounds(&state.map, &gate, 1);
        assert_eq!(bounds.size() * 2.0, vec2(140.0, 60.0));
        assert_eq!(bounds.y, 170.0);
        assert!(!crate::map_transition::contains(
            &gate,
            bounds.center().x as i16,
            bounds.center().y as i16
        ));
        for zoom in 1..=4 {
            let world = WorldView::new(1024.0, 600.0, zoom);
            let camera = vec2(240.0, 72.0);
            let pointer = (bounds.center() - camera) * world.scale;
            assert!(bounds.contains(world.screen_to_world(pointer, camera)));
        }
    }

    #[test]
    fn sign_layout_keeps_edge_exits_inside_map_and_wraps_long_names() {
        let (state, mut gate) = scene();
        for (min_x, max_x) in [(0, 24), (936, 960)] {
            gate.min_x = min_x;
            gate.max_x = max_x;
            let bounds = popup_bounds(&state.map, &gate, 1);
            assert!(bounds.x > 30.0 && bounds.right() < state.map.pixel_width() as f32 - 30.0);
        }
        gate.name = "Vách núi đen".to_owned();
        let bounds = popup_bounds(&state.map, &gate, 2);
        assert_eq!(bounds.size(), vec2(110.0, 40.0));
    }

    #[test]
    fn signs_only_appear_nearby_and_respect_tutorial_visibility() {
        let (mut state, gate) = scene();
        let bounds = popup_bounds(&state.map, &gate, 1);
        let view = Rect::new(0.0, 0.0, 512.0, 300.0);
        assert!(popup_visible(&state, bounds, view));
        state.player.x = 100;
        assert!(!popup_visible(&state, bounds, view));
        for index in 0..=6 {
            state.task = Some(crate::state::TaskInfo {
                index,
                ..Default::default()
            });
            assert_eq!(
                popup_visible(&state, bounds, view),
                index == 1 || index >= 6
            );
        }
        state.task = None;
        state.player.x = 380;
        assert!(!popup_visible(
            &state,
            bounds,
            Rect::new(600.0, 0.0, 300.0, 300.0)
        ));
    }

    #[test]
    fn single_click_activates_a_nearby_gate_and_walks_to_a_distant_one() {
        for offline in [false, true] {
            let (mut state, _) = scene();
            state.map.waypoints[0].is_offline = offline;
            let (mut net, sent) = NetworkSession::recording();
            activate(&mut state, &mut net, 0);
            assert_eq!(state.target.waypoint_index, Some(0));
            assert!(state.map.is_loading);
            assert_eq!(
                sent.try_iter().last().unwrap().command,
                if offline { -33 } else { -23 }
            );
        }
        let (mut state, _) = scene();
        state.player.x = 280;
        let (mut net, sent) = NetworkSession::recording();
        activate(&mut state, &mut net, 0);
        assert!(!state.map.is_loading);
        assert!(state.player.motion.move_point.is_some());
        assert!(sent.try_recv().is_err());
    }
}
