use super::*;
use crate::clock::Instant;
use std::time::Duration;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_detail_layout_uses_a_companion_panel_or_a_closed_narrow_overlay() {
        let wide = StatsLayout::new(UiView::new(1024.0, 600.0), 64);
        assert!(!wide.overlay);
        assert_eq!(wide.bounds.x, 356.0);
        assert_eq!(wide.bounds.w, 220.0);
        assert_eq!(wide.row_height, 24.0);
        assert!(wide.bounds.bottom() <= 600.0);
        let narrow = StatsLayout::new(
            UiView {
                scale: 1.0,
                width: 520.0,
                height: 360.0,
            },
            64,
        );
        assert!(narrow.overlay);
        assert!(narrow.bounds.x >= 0.0);
        assert!(narrow.bounds.right() <= 520.0);
        assert!(narrow.bounds.bottom() <= 360.0);
        let mut details = StatDetailsUi::default();
        assert!(details.expanded(wide));
        assert!(!details.expanded(narrow));
        details.open();
        assert!(details.expanded(narrow));
        let small_view = UiView::new(640.0, 360.0);
        let small = StatsLayout::new(small_view, 64);
        assert!(small.bounds.right() * small_view.scale <= 640.0);
        assert!(small.bounds.bottom() * small_view.scale <= 360.0);
    }

    #[test]
    fn detail_requests_match_the_csharp_one_second_throttle_and_reopen_refresh() {
        let (mut net, sent) = NetworkSession::local();
        let mut details = StatDetailsUi::default();
        let start = Instant::now();
        details.request(0, &mut net, start);
        assert_eq!(sent.try_recv().unwrap(), build_detailed_stats(false));
        details.request(0, &mut net, start + Duration::from_millis(999));
        assert!(sent.try_recv().is_err());
        details.request(0, &mut net, start + Duration::from_secs(1));
        assert_eq!(sent.try_recv().unwrap(), build_detailed_stats(false));
        details.request(1, &mut net, start + Duration::from_millis(1001));
        assert_eq!(sent.try_recv().unwrap(), build_detailed_stats(true));
        details.deactivate();
        details.request(0, &mut net, start + Duration::from_millis(1002));
        assert_eq!(sent.try_recv().unwrap(), build_detailed_stats(false));
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn details_do_not_attach_to_shops_zones_boxes_or_custom_tools() {
        for panel in [
            ActivePanel::Shop,
            ActivePanel::ZoneList,
            ActivePanel::Box,
            ActivePanel::Xmap,
            ActivePanel::PacketLog,
            ActivePanel::None,
        ] {
            assert!(!StatDetailsUi::supports(panel));
        }
        for panel in [
            ActivePanel::Inventory,
            ActivePanel::Skills,
            ActivePanel::MainMenu,
            ActivePanel::CharacterStats,
            ActivePanel::Pet,
        ] {
            assert!(StatDetailsUi::supports(panel));
        }
        assert_eq!(StatDetailsUi::subject(ActivePanel::CharacterStats), Some(0));
        assert_eq!(StatDetailsUi::subject(ActivePanel::Pet), Some(1));
    }
}

#[derive(Clone, Copy, Debug)]
struct StatsLayout {
    bounds: Rect,
    rows: Rect,
    row_height: f32,
    visible_rows: usize,
    overlay: bool,
}

impl StatsLayout {
    fn new(view: UiView, count: usize) -> Self {
        let start = SidebarLayout::new(view).bounds.right() + 6.0;
        let available = view.width - start - 6.0;
        let overlay = available < 190.0;
        let width = if overlay {
            (view.width - 16.0).min(220.0)
        } else {
            available.min(220.0)
        };
        let row_height = if width < 180.0 { 42.0 } else { 24.0 };
        let top = (view.height / 6.0).clamp(6.0, 116.0);
        let visible_rows =
            (((view.height - top - 84.0) / row_height).floor().max(1.0) as usize).min(count.max(1));
        let bounds = Rect::new(
            if overlay {
                view.width - width - 8.0
            } else {
                start
            },
            top,
            width,
            72.0 + visible_rows as f32 * row_height,
        );
        Self {
            bounds,
            rows: Rect::new(
                bounds.x + 8.0,
                top + 38.0,
                width - 16.0,
                visible_rows as f32 * row_height,
            ),
            row_height,
            visible_rows,
            overlay,
        }
    }
}

#[derive(Default)]
pub(super) struct StatDetailsUi {
    collapsed: bool,
    narrow_opened: bool,
    opened_at: Option<Instant>,
    active_subject: Option<usize>,
    next_request: Option<Instant>,
    scroll: ScrollState,
}

impl StatDetailsUi {
    pub(super) fn subject(panel: ActivePanel) -> Option<usize> {
        match panel {
            ActivePanel::MainMenu
            | ActivePanel::Inventory
            | ActivePanel::Equipment
            | ActivePanel::Skills
            | ActivePanel::CharacterStats => Some(0),
            ActivePanel::Pet => Some(1),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) fn supports(panel: ActivePanel) -> bool {
        Self::subject(panel).is_some()
    }

    pub(super) fn deactivate(&mut self) {
        self.active_subject = None;
        self.next_request = None;
    }

    pub(super) fn open(&mut self) {
        self.collapsed = false;
        self.narrow_opened = true;
    }

    pub(super) fn collapse(&mut self) {
        self.collapsed = true;
        self.narrow_opened = false;
    }

    fn toggle_rect(view: UiView) -> Rect {
        let sidebar = SidebarLayout::new(view);
        Rect::new(
            sidebar.bounds.w - 34.0,
            sidebar.header.bottom() - 24.0,
            28.0,
            20.0,
        )
    }

    fn expanded(&self, layout: StatsLayout) -> bool {
        !self.collapsed && (!layout.overlay || self.narrow_opened)
    }

    pub(super) fn contains(&self, ui: &UiController, state: &GameState, point: Vec2) -> bool {
        let Some(subject) = Self::subject(state.active_panel) else {
            return false;
        };
        let count = state.detailed_stat_rows(subject).count();
        let layout = StatsLayout::new(ui.view, count);
        Self::toggle_rect(ui.view).contains(point)
            || (self.expanded(layout) && layout.bounds.contains(point))
    }

    fn request(&mut self, subject: usize, net: &mut NetworkSession, now: Instant) {
        if self.active_subject != Some(subject) {
            self.scroll = ScrollState::default();
            self.next_request = None;
            self.active_subject = Some(subject);
        }
        if self.next_request.is_none_or(|next| now >= next) {
            self.next_request = Some(now + Duration::from_secs(1));
            net.send(build_detailed_stats(subject == 1));
        }
    }
}

fn draw_eye_icon(center: Vec2, open: bool) {
    let outline = if open {
        Color::from_rgba(24, 34, 52, 245)
    } else {
        Color::from_rgba(65, 58, 52, 200)
    };
    let rx = 10.0_f32;
    let ry = 6.2_f32;
    let segments = 12usize;
    for i in 0..segments {
        let t0 = i as f32 / segments as f32;
        let t1 = (i + 1) as f32 / segments as f32;
        let x0 = center.x - rx + t0 * (rx * 2.0);
        let x1 = center.x - rx + t1 * (rx * 2.0);
        let arch0 = (t0 * std::f32::consts::PI).sin() * ry;
        let arch1 = (t1 * std::f32::consts::PI).sin() * ry;
        draw_line(x0, center.y - arch0, x1, center.y - arch1, 1.8, outline);
        draw_line(x0, center.y + arch0, x1, center.y + arch1, 1.8, outline);
    }
    draw_circle_lines(center.x, center.y, 4.0, 1.5, outline);
    draw_circle(center.x, center.y, 2.0, outline);
    if !open {
        draw_line(
            center.x - 9.0,
            center.y + 6.5,
            center.x + 9.0,
            center.y - 6.5,
            2.0,
            Color::from_rgba(195, 45, 35, 245),
        );
    }
}

pub(super) fn draw(ui: &mut UiController, state: &GameState, net: &mut NetworkSession) {
    let Some(subject) = StatDetailsUi::subject(state.active_panel) else {
        ui.panel_ui.stats.deactivate();
        return;
    };
    ui.panel_ui.stats.request(subject, net, Instant::now());
    let snapshot = state.detailed_stats[subject].as_ref();
    let rows = state.detailed_stat_rows(subject);
    let row_count = rows.clone().count();
    let mut layout = StatsLayout::new(ui.view, row_count);
    let toggle = StatDetailsUi::toggle_rect(ui.view);
    let expanded_now = ui.panel_ui.stats.expanded(layout);
    draw_eye_icon(toggle.center(), expanded_now);
    if ui.capture_pointer(toggle) && is_mouse_button_pressed(MouseButton::Left) {
        let expanded = ui.panel_ui.stats.expanded(layout);
        ui.panel_ui.stats.collapsed = expanded;
        ui.panel_ui.stats.narrow_opened = !expanded;
        if !expanded {
            ui.panel_ui.stats.opened_at = Some(Instant::now());
        }
    }
    if !ui.panel_ui.stats.expanded(layout) {
        return;
    }
    let stats_slide_x = if let Some(opened_at) = ui.panel_ui.stats.opened_at {
        let t = (opened_at.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
        if t >= 1.0 {
            ui.panel_ui.stats.opened_at = None;
            0.0
        } else {
            let ease = 1.0 - (1.0 - t).powi(3);
            -(1.0 - ease) * 32.0
        }
    } else {
        0.0
    };
    layout.bounds.x += stats_slide_x;
    layout.rows.x += stats_slide_x;
    let panel = layout.bounds;
    ui.capture_pointer(panel);
    draw_rectangle(
        panel.x,
        panel.y,
        panel.w,
        panel.h,
        Color::from_rgba(14, 10, 8, 186),
    );
    draw_rectangle_lines(
        panel.x,
        panel.y,
        panel.w,
        panel.h,
        1.5,
        Color::from_rgba(44, 34, 24, 210),
    );
    let collapse = Rect::new(panel.right() - 32.0, panel.y + 2.0, 30.0, 30.0);
    clip(ui, Some(panel));
    let shadow = Color::from_rgba(0, 0, 0, 225);
    let stat_yellow = Color::from_rgba(255, 255, 42, 255);
    let set_red = Color::from_rgba(255, 28, 28, 255);
    let title = if subject == 1 {
        "Chỉ số đệ tử"
    } else {
        "Chỉ số sư phụ"
    };
    text(
        ui,
        title,
        panel.point() + vec2(9.0, 9.0),
        15.0,
        true,
        shadow,
        0,
    );
    text(
        ui,
        title,
        panel.point() + vec2(8.0, 8.0),
        15.0,
        true,
        stat_yellow,
        0,
    );
    text(
        ui,
        "-",
        collapse.point() + vec2(15.0, 6.0),
        17.0,
        true,
        WHITE,
        2,
    );
    if ui.capture_pointer(collapse) && is_mouse_button_pressed(MouseButton::Left) {
        ui.panel_ui.stats.collapsed = true;
    }
    let status = match snapshot {
        None => Some("Đang tải từ server..."),
        Some(snapshot) if !snapshot.available => Some(if subject == 1 {
            "Chưa có đệ tử"
        } else {
            "Chưa có nhân vật"
        }),
        Some(snapshot) if snapshot.received_at.elapsed() > Duration::from_secs(5) => {
            Some("Đang cập nhật...")
        }
        _ => None,
    };
    if let Some(status) = status {
        text(
            ui,
            status,
            panel.point() + vec2(12.0, 48.0),
            15.0,
            true,
            stat_yellow,
            0,
        );
    } else {
        // Pre-expand rows so long Set descriptions wrap cleanly onto multiple red lines
        enum StatLine {
            Pair(String, String),
            WrappedRed(String),
        }
        let mut rendered_lines: Vec<StatLine> = Vec::with_capacity(row_count + 3);
        for (label, value) in rows {
            let set_row = label.starts_with("Sét ") || label.starts_with("Set ");
            if set_row {
                let full = if value.is_empty() {
                    format!("{label}:")
                } else {
                    format!("{label}: {value}")
                };
                for wrapped in lines(ui, &full, layout.rows.w - 4.0, 14.5, true) {
                    rendered_lines.push(StatLine::WrappedRed(wrapped));
                }
            } else {
                rendered_lines.push(StatLine::Pair(format!("{label}:"), value.to_owned()));
            }
        }
        let length = rendered_lines.len() as f32 * layout.row_height;
        let scroll_input = input(ui, false);
        ui.panel_ui
            .stats
            .scroll
            .update(layout.rows, length, false, scroll_input);
        clip(ui, Some(layout.rows));
        for (index, entry) in rendered_lines.iter().enumerate() {
            let top =
                layout.rows.y + index as f32 * layout.row_height - ui.panel_ui.stats.scroll.offset;
            if top + layout.row_height < layout.rows.y || top >= layout.rows.bottom() {
                continue;
            }
            match entry {
                StatLine::Pair(label, value) => {
                    text(
                        ui,
                        label,
                        vec2(layout.rows.x + 1.0, top + 1.0),
                        14.5,
                        true,
                        shadow,
                        0,
                    );
                    text(
                        ui,
                        label,
                        vec2(layout.rows.x, top),
                        14.5,
                        true,
                        stat_yellow,
                        0,
                    );
                    let val_pos = vec2(
                        layout.rows.right(),
                        top + if layout.row_height > 28.0 { 18.0 } else { 0.0 },
                    );
                    text(ui, value, val_pos + vec2(1.0, 1.0), 14.5, true, shadow, 1);
                    text(ui, value, val_pos, 14.5, true, stat_yellow, 1);
                }
                StatLine::WrappedRed(line) => {
                    text(
                        ui,
                        line,
                        vec2(layout.rows.x + 1.0, top + 1.0),
                        14.5,
                        true,
                        shadow,
                        0,
                    );
                    text(ui, line, vec2(layout.rows.x, top), 14.5, true, set_red, 0);
                }
            }
        }
        clip(ui, Some(panel));
        if rendered_lines.len() > layout.visible_rows {
            let first = (ui.panel_ui.stats.scroll.offset / layout.row_height).floor() as usize;
            text(
                ui,
                &format!(
                    "{}-{}/{}  >",
                    first + 1,
                    (first + layout.visible_rows).min(rendered_lines.len()),
                    rendered_lines.len()
                ),
                vec2(panel.center().x, panel.bottom() - 28.0),
                15.0,
                true,
                stat_yellow,
                2,
            );
        }
    }
    clip(ui, None);
}
