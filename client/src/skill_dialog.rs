//! Use the same skill decisions and input state as the native menu.
use super::illustrated_pages::{CHESTNUT, LEAF, SKY, framed_icon, rule};
use super::menu_art::{BLUE, BROWN, Desk, GOLD, GREEN, ORANGE, RED, SAND, box_at};
use super::*;
use crate::state::SkillTemplate;

pub(in crate::render::legacy_panels) fn skill_dialog_event(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    selection: SkillSelection,
    template: Option<&SkillTemplate>,
    content: &[(String, bool, u32)],
    captions: &[String],
) -> Option<ContextMenuEvent> {
    let binding = matches!(selection, SkillSelection::Shortcut(_));
    let stat = match selection {
        SkillSelection::Stat(i) | SkillSelection::ConfirmStat(i) => Some(i),
        _ => None,
    };
    let confirm = matches!(selection, SkillSelection::ConfirmStat(_));
    let (id, title) = if let Some(idx) = stat {
        (
            STAT_ICON_IDS[idx as usize],
            format!("Nâng {} gốc", skill_ui::stat_name(idx)),
        )
    } else {
        let t = template?;
        (t.icon_id, t.name.clone())
    };
    let width = if binding {
        878.
    } else if stat.is_some() {
        714.
    } else {
        575.
    };
    let v = ui.full_screen_rect();
    let u = ((v.w - 28.) / width)
        .min((v.h - 20.) / 525.)
        .min(1.1)
        .max(0.1);
    let mut rows = Vec::new();
    if binding {
        rows.push(("Chọn ô phím tắt".to_string(), true, SKY));
    } else if let Some(idx) = stat.filter(|_| confirm) {
        let gain = skill_ui::stat_gain(state, idx);
        let suffix = if idx == 4 { "%" } else { "" };
        rows.push((
            format!("Tăng {} thêm {gain}{suffix}?", skill_ui::stat_name(idx)),
            true,
            SKY,
        ));
        rows.push((
            format!(
                "Chi phí  {} tiềm năng",
                format_number_vi(skill_ui::stat_cost(state, idx, 1))
            ),
            false,
            BROWN,
        ));
    } else if let Some(idx) = stat {
        rows.push((content[0].0.clone(), true, SKY));
        rows.push((
            format!(
                "Dùng {} tiềm năng để tăng {} {}.",
                format_number_vi(skill_ui::stat_cost(state, idx, 1)),
                skill_ui::stat_gain(state, idx),
                skill_ui::stat_name(idx)
            ),
            false,
            BROWN,
        ));
    } else {
        for (i, (value, bold, _)) in content.iter().enumerate() {
            if (i == 0 && !confirm) || value.trim().is_empty() {
                continue;
            }
            // The current server uses "Ngojc" as a placeholder for the skill description.
            if i == 1 && !confirm && value.trim() == "Ngojc" {
                continue;
            }
            if !confirm && (value.starts_with("Cấp độ:") || value == "Chưa học") {
                continue;
            }
            if value.starts_with("Để học") && template.is_some_and(|t| t.skill_type == 4) {
                rows.push((
                    "Học tuyệt kĩ tại Whis (Hành tinh Bill)".to_owned(),
                    true,
                    LEAF,
                ));
                continue;
            }
            if value == "--" && (rows.is_empty() || rows.last().is_some_and(|(s, _, _)| s == "--"))
            {
                continue;
            }
            let ink = if value.starts_with("Cấp kế")
                || value.starts_with("Để học")
                || value.contains("tối đa")
            {
                LEAF
            } else if *bold {
                SKY
            } else {
                BROWN
            };
            for line in lines(ui, value, (width - 104.) * u, 21. * u, true) {
                rows.push((line, *bold, ink));
            }
        }
    }
    let step = |s: &str| if s == "--" { 18. } else { 32. };
    let length = rows.iter().map(|(t, _, _)| step(t)).sum::<f32>();
    let body_h = length.clamp(35., 284.);
    let btn_h = if binding {
        91.
    } else if stat.is_some() && !confirm {
        71.
    } else {
        62.
    };
    let height = 106. + body_h + 40. + btn_h + 23.;
    let origin = v.center() - vec2(width, height) * u * 0.5;
    draw_rectangle(v.x, v.y, v.w, v.h, Color::from_rgba(25, 15, 13, 138));
    let mut d = Desk {
        ui,
        assets,
        net,
        origin,
        u,
    };
    let card = box_at(0., 0., width, height);
    let body = box_at(22., 94., width - 44., body_h + 34.);
    let outer = d.r(card);
    let shadow = d.r(box_at(4., 6., width, height));
    draw_rounded_solid_mesh(shadow, 11. * u, Color::from_rgba(38, 16, 5, 120));
    d.panel(card, 0xffe6b9);
    framed_icon(&mut d, id, 58., 50., 63., true);
    d.label(&title, 105., 39., 27., width - 195., CHESTNUT, 0);
    let subtitle = if stat.is_some() {
        format!("Tiềm năng  {}", format_number_vi(state.player.potential))
    } else if binding {
        "Gán phím tắt".to_owned()
    } else if let Some(t) = template
        && let Some(s) = skill_ui::learned(state, t)
    {
        format!("Đã học  ·  Cấp {} / {}", s.point, t.max_point)
    } else {
        "Chưa học".to_owned()
    };
    d.label(&subtitle, 105., 68., 18., width - 195., LEAF, 0);
    let close = box_at(width - 69., 27., 45., 45.);
    let cross = d.r(close);
    let hover = d.ui.capture_pointer(cross);
    d.button_face(close, RED, hover);
    d.button_text(close, "X", RED, 23.);
    let close_tap = d.ui.pointer_tapped(cross);
    d.well(body);
    let area = d.r(box_at(body.x + 7., body.y + 17., body.w - 14., body_h));
    let ev = input(d.ui, false);
    d.ui.panel_ui.detail.update(area, length * u, false, ev);
    let offset = d.ui.panel_ui.detail.offset;
    let mut y = body.y + 17. - offset / u + (body_h - length).max(0.) * 0.5;
    clip(d.ui, Some(area));
    for (text, strong, ink) in rows {
        let h = step(&text);
        if text == "--" {
            rule(&d, 49., y + h * 0.5, width - 49.);
        } else {
            d.label(
                &text,
                width * 0.5,
                y + h * 0.5,
                if strong { 21. } else { 19. },
                width - 94.,
                ink,
                2,
            );
        }
        y += h;
    }
    clip(d.ui, None);
    scrollbar(d.ui, area, offset, length * u, u);
    let strip = d.r(box_at(20., height - btn_h - 22., width - 40., btn_h));
    let layout = ContextMenuLayout::skill_dialog(outer, strip, captions.len(), 9. * u);
    let input = input(d.ui, true);
    let enabled = d.ui.input_enabled.get();
    let ctx = &mut d.ui.panel_ui.context_menu;
    let key = if enabled {
        let next = is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::Down);
        let prev = is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::Up);
        ctx.update_keyboard(
            layout,
            captions.len(),
            i8::from(next) - i8::from(prev),
            is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter),
        )
    } else {
        None
    };
    let ready = ctx.is_ready_for_click();
    let event = ctx
        .update(layout, input)
        .filter(|ev| ready || matches!(ev, ContextMenuEvent::Dismiss));
    let selected = ctx.selected_action();
    d.ui.capture_pointer(outer);
    let shortcuts = state.player.skill_shortcut_templates();
    for (i, label) in captions.iter().enumerate() {
        let r = layout.button(i, 0.);
        let a = box_at((r.x - origin.x) / u, (r.y - origin.y) / u, r.w / u, r.h / u);
        let over = d.ui.capture_pointer(r);
        let pressed = over || selected == Some(i);
        let paint = if label.starts_with("Tắt") {
            RED
        } else if label == "Hủy" || label == "Đóng" {
            SAND
        } else if label.contains("cộng") {
            BLUE
        } else if pressed {
            GREEN
        } else if binding {
            GOLD
        } else {
            ORANGE
        };
        d.button_face(a, paint, over);
        if binding {
            let x = a.center().x;
            if let Some(id) = shortcuts[i].and_then(|tpl| {
                state
                    .player
                    .skills
                    .iter()
                    .find(|s| s.template_id == tpl)
                    .map(|s| s.icon_id)
            }) {
                framed_icon(&mut d, id, x, a.y + 32., 45., true);
            } else {
                d.label(
                    "Trống",
                    x,
                    a.y + 31.,
                    16.,
                    a.w - 9.,
                    if pressed { 0xf6fff0 } else { 0x82480e },
                    2,
                );
            }
            d.button_text(box_at(a.x, a.y + 56., a.w, 29.), label, paint, 16.);
        } else {
            let multi = label.starts_with('+') && label.contains('\n');
            let formatted = if multi {
                label.clone()
            } else {
                label.replace('\n', " ")
            };
            let h = if multi { 25. } else { 28. };
            let start = a.center().y - formatted.lines().count() as f32 * h * 0.5;
            for (j, line) in formatted.lines().enumerate() {
                d.button_text(
                    box_at(a.x + 3., start + j as f32 * h, a.w - 6., h),
                    line,
                    paint,
                    if multi { 18. } else { 20. },
                );
            }
        }
    }
    if close_tap {
        if confirm {
            return captions
                .iter()
                .position(|v| v == "Hủy")
                .map(ContextMenuEvent::Action);
        }
        return Some(ContextMenuEvent::Dismiss);
    }
    event.or(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn action_hitboxes_match_the_scaled_skill_buttons() {
        for u in [0.45, 0.67, 1., 1.1] {
            for count in [1, 2, 3, 4, 10] {
                let strip = box_at(
                    32.,
                    70.,
                    (if count == 10 { 838. } else { 535. }) * u,
                    70. * u,
                );
                let layout = ContextMenuLayout::skill_dialog(
                    box_at(0., 0., 1040., 460.),
                    strip,
                    count,
                    9. * u,
                );
                for i in 0..count {
                    let a = layout.button(i, 0.);
                    assert!(a.x >= strip.x && a.right() <= strip.right());
                    let mut ctx = ContextMenuState::default();
                    ctx.update(
                        layout,
                        ScrollInput {
                            pointer: a.center(),
                            pressed: true,
                            down: true,
                            ..Default::default()
                        },
                    );
                    assert_eq!(
                        ctx.update(
                            layout,
                            ScrollInput {
                                pointer: a.center(),
                                released: true,
                                ..Default::default()
                            }
                        ),
                        Some(ContextMenuEvent::Action(i))
                    );
                }
            }
        }
    }
}
