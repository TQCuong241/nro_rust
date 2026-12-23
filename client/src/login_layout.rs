use macroquad::prelude::{Rect, Vec2, vec2};

pub const FIELD_HEIGHT: f32 = 21.0;

#[derive(Debug)]
pub struct LoginBackdrop {
    camera_x: f64,
    pending_ticks: f64,
}

impl Default for LoginBackdrop {
    fn default() -> Self {
        Self {
            camera_x: 100.0,
            pending_ticks: 0.0,
        }
    }
}

impl LoginBackdrop {
    pub fn advance(&mut self, seconds: f64, width: f32, wrap: bool) -> f32 {
        if seconds.is_finite() && seconds > 0.0 {
            self.pending_ticks += seconds.min(1.0) * 100.0;
            let ticks = (self.pending_ticks + 0.000_001).floor();
            self.pending_ticks = (self.pending_ticks - ticks).max(0.0);
            self.camera_x += ticks;
        }
        if wrap {
            self.camera_x = 100.0
                + (self.camera_x - 100.0)
                    .rem_euclid((f64::from(width.floor()) * 3.0 + 1.0).max(1.0));
        }
        self.camera_x as f32
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TitleLayout {
    pub logo: Vec2,
    pub accounts: Rect,
    pub options: Rect,
    center: f32,
    top: f32,
}

impl TitleLayout {
    pub fn new(width: f32, height: f32, commands: usize) -> Self {
        let center = (width as i32 / 2) as f32;
        let top = (height as i32 / 2) as f32 - 15.0 * commands as f32;
        Self {
            logo: vec2(center, (top - 15.0).max(25.0)),
            accounts: Rect::new(5.0, height - 31.0, 76.0, 24.0),
            options: Rect::new(width - 81.0, height - 29.0, 76.0, 24.0),
            center,
            top,
        }
    }

    pub fn button(self, index: usize) -> Rect {
        Rect::new(
            self.center - 80.0,
            self.top + 28.0 + index as f32 * 30.0,
            160.0,
            24.0,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CreationLayout {
    pub popup: Option<Rect>,
    pub name: Rect,
    pub gender_y: f32,
    pub hair_y: f32,
    pub row_height: f32,
    pub create: Rect,
    pub back: Rect,
    center: f32,
}

impl CreationLayout {
    pub fn new(width: f32, height: f32) -> Self {
        let center = (width as i32 / 2) as f32;
        let popup = (width < 200.0).then(|| Rect::new(center - 64.0, 10.0, 128.0, 100.0));
        let row_height = if width as i32 == 128 { 20.0 } else { 30.0 };
        let (name, gender_y, hair_y) = if let Some(popup) = popup {
            (
                Rect::new(popup.x + 45.0, popup.y + 12.0, 60.0, FIELD_HEIGHT),
                popup.y + 30.0 + row_height,
                popup.y + 30.0 + row_height * 2.0,
            )
        } else {
            let (gender_y, spacing) = if width > height {
                (100.0, 45.0)
            } else {
                (110.0, 60.0)
            };
            (
                Rect::new(center - 80.0, 35.0, 160.0, FIELD_HEIGHT),
                gender_y,
                gender_y + spacing,
            )
        };
        Self {
            popup,
            name,
            gender_y,
            hair_y,
            row_height,
            create: Rect::new(
                if width < 240.0 {
                    width - 71.0
                } else {
                    center - 35.0
                },
                height - 27.0,
                68.0,
                25.0,
            ),
            back: Rect::new(1.0, height - 27.0, 68.0, 25.0),
            center,
        }
    }

    pub fn choice(self, index: usize, hair: bool) -> Vec2 {
        vec2(
            self.center - 78.0 + index as f32 * 78.0,
            if hair { self.hair_y } else { self.gender_y },
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ServerGrid {
    pub columns: usize,
    pub count: usize,
    left: f32,
    top: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum GridDirection {
    Left,
    Right,
    Up,
    Down,
}

impl ServerGrid {
    pub fn new(width: f32, height: f32, count: usize) -> Self {
        let columns = if width > 243.0 { 3 } else { 2 };
        Self::with_columns(width, height, count, columns)
    }

    pub fn accounts(width: f32, height: f32, count: usize) -> Self {
        Self::with_columns(
            width,
            height,
            count,
            if width > 243.0 && count >= 3 { 3 } else { 2 },
        )
    }

    fn with_columns(width: f32, height: f32, count: usize, columns: usize) -> Self {
        let rows = count.div_ceil(columns);
        Self {
            columns,
            count,
            left: (width as i32 / 2 - (columns * 81) as i32 / 2) as f32,
            top: (height as i32 / 2 - (rows * 31) as i32 / 2) as f32,
        }
    }

    pub fn button(self, index: usize) -> Rect {
        Rect::new(
            self.left + (index % self.columns * 81) as f32,
            self.top + (index / self.columns * 31) as f32,
            76.0,
            24.0,
        )
    }

    pub fn navigate(self, selected: usize, direction: GridDirection) -> usize {
        let selected = selected.min(self.count.saturating_sub(1));
        if self.count == 0 {
            return 0;
        }
        let next = match direction {
            GridDirection::Left if !selected.is_multiple_of(self.columns) => selected - 1,
            GridDirection::Right if selected % self.columns + 1 < self.columns => selected + 1,
            GridDirection::Up if selected >= self.columns => selected - self.columns,
            GridDirection::Down
                if selected / self.columns + 1 < self.count.div_ceil(self.columns) =>
            {
                selected + self.columns
            }
            _ => selected,
        };
        next.min(self.count - 1)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EndpointLayout {
    pub popup: Rect,
    pub input: Rect,
}

impl EndpointLayout {
    pub fn new(width: f32, height: f32) -> Self {
        let padding = if width <= 176.0 { 10.0 } else { 40.0 };
        Self {
            popup: Rect::new(padding, height - 103.0, width - padding * 2.0, 69.0),
            input: Rect::new(
                padding + 10.0,
                height - FIELD_HEIGHT - 41.0,
                width - (padding + 10.0) * 2.0,
                FIELD_HEIGHT,
            ),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AccountEditorLayout {
    pub popup: Rect,
    pub username: Rect,
    pub password: Rect,
    pub server: Rect,
    pub confirm: Rect,
    pub back: Rect,
}

impl AccountEditorLayout {
    pub fn new(width: f32, height: f32) -> Self {
        let center = (width as i32 / 2) as f32;
        let top = (height as i32 / 2 - 85) as f32;
        let left = center - 80.0;
        Self {
            popup: Rect::new(center - 125.0, top, 250.0, 170.0),
            username: Rect::new(left, top + 50.0, 160.0, FIELD_HEIGHT),
            password: Rect::new(left, top + 60.0 + FIELD_HEIGHT, 160.0, FIELD_HEIGHT),
            server: Rect::new(left, top + 70.0 + FIELD_HEIGHT * 2.0, 160.0, 24.0),
            confirm: Rect::new(left, top + 140.0, 76.0, 24.0),
            back: Rect::new(left + 84.0, top + 140.0, 76.0, 24.0),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MenuStrip {
    pub viewport: Rect,
    pub content_width: f32,
    left: f32,
}

impl MenuStrip {
    pub fn new(width: f32, height: f32, count: usize) -> Self {
        let content_width = count as f32 * 60.0;
        let left = ((width - content_width) * 0.5).floor().max(1.0);
        Self {
            viewport: Rect::new(left, height - 62.0, content_width.min(width - 2.0), 60.0),
            content_width,
            left,
        }
    }

    pub fn button(self, index: usize, offset: f32) -> Rect {
        Rect::new(
            self.left + index as f32 * 60.0 - offset,
            self.viewport.y,
            60.0,
            60.0,
        )
    }

    pub fn reveal(self, selected: usize, offset: f32) -> f32 {
        let button = self.button(selected, offset);
        let offset = if button.x < self.viewport.x {
            offset + button.x - self.viewport.x
        } else if button.right() > self.viewport.right() {
            offset + button.right() - self.viewport.right()
        } else {
            offset
        };
        offset.clamp(0.0, (self.content_width - self.viewport.w).max(0.0))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MessageLayout {
    pub popup: Rect,
    pub content: Rect,
    pub confirm: Rect,
    pub content_height: f32,
}

impl MessageLayout {
    pub fn wrap_width(width: f32) -> f32 {
        width - Self::padding(width) * 2.0 - 20.0
    }

    fn padding(width: f32) -> f32 {
        if width <= 176.0 {
            10.0
        } else if width > 320.0 {
            80.0
        } else {
            35.0
        }
    }

    pub fn new(width: f32, height: f32, lines: usize, line_height: f32) -> Self {
        let padding = Self::padding(width);
        let content_height = lines as f32 * line_height;
        let natural_height = if lines >= 5 {
            content_height + 20.0
        } else {
            80.0
        };
        let popup_height = natural_height.min((height - 58.0).max(30.0));
        let popup = Rect::new(
            padding,
            height - popup_height - 38.0,
            width - padding * 2.0,
            popup_height,
        );
        let text_height = content_height.min(popup_height - 20.0);
        Self {
            popup,
            content: Rect::new(
                popup.x + 10.0,
                popup.y + (popup_height - text_height) * 0.5 - 2.0,
                popup.w - 20.0,
                text_height,
            ),
            confirm: Rect::new((width as i32 / 2 - 35) as f32, height - 50.0, 76.0, 24.0),
            content_height,
        }
    }
}

pub fn wrap_native_text(value: &str, maximum: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in value.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if measure(&candidate) <= maximum {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            for character in word.chars() {
                let mut candidate = line.clone();
                candidate.push(character);
                if !line.is_empty() && measure(&candidate) > maximum {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(character);
            }
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_backdrop_moves_at_the_original_logic_rate_not_the_render_frame_rate() {
        for fps in [30, 60, 144, 240] {
            let mut backdrop = LoginBackdrop::default();
            for _ in 0..fps * 2 {
                backdrop.advance(1.0 / f64::from(fps), 512.0, true);
            }
            assert_eq!(backdrop.advance(0.0, 512.0, true), 300.0, "{fps} FPS");
        }
    }

    #[test]
    fn login_backdrop_wraps_only_on_the_screens_that_reset_the_csharp_camera() {
        let mut wrapped = LoginBackdrop::default();
        let mut title = LoginBackdrop::default();
        for _ in 0..6 {
            wrapped.advance(1.0, 176.0, true);
            title.advance(1.0, 176.0, false);
        }
        assert_eq!(wrapped.advance(0.0, 176.0, true), 171.0);
        assert_eq!(title.advance(0.0, 176.0, false), 700.0);
        for seconds in [f64::NAN, f64::INFINITY, -1.0] {
            assert_eq!(wrapped.advance(seconds, 176.0, true), 171.0);
        }
    }

    #[test]
    fn title_commands_and_logo_follow_server_list_screen_for_each_saved_account_state() {
        for count in 3..=5 {
            let layout = TitleLayout::new(512.0, 300.0, count);
            let top = 150.0 - 15.0 * count as f32;
            assert_eq!(layout.logo, vec2(256.0, (top - 15.0).max(25.0)));
            for index in 0..count {
                assert_eq!(
                    layout.button(index),
                    Rect::new(176.0, top + 28.0 + index as f32 * 30.0, 160.0, 24.0)
                );
            }
            assert_eq!(layout.accounts, Rect::new(5.0, 269.0, 76.0, 24.0));
            assert_eq!(layout.options, Rect::new(431.0, 271.0, 76.0, 24.0));
        }
    }

    #[test]
    fn character_creation_matches_native_landscape_and_portrait_choice_rows() {
        let landscape = CreationLayout::new(512.0, 300.0);
        assert!(landscape.popup.is_none());
        assert_eq!(landscape.name, Rect::new(176.0, 35.0, 160.0, FIELD_HEIGHT));
        assert_eq!(landscape.choice(0, false), vec2(178.0, 100.0));
        assert_eq!(landscape.choice(2, true), vec2(334.0, 145.0));
        assert_eq!(landscape.create, Rect::new(221.0, 273.0, 68.0, 25.0));
        assert_eq!(landscape.back, Rect::new(1.0, 273.0, 68.0, 25.0));
        let portrait = CreationLayout::new(240.0, 420.0);
        assert_eq!(portrait.choice(0, false), vec2(42.0, 110.0));
        assert_eq!(portrait.choice(2, true), vec2(198.0, 170.0));
    }

    #[test]
    fn compact_character_creation_uses_the_original_128_pixel_frame_and_narrow_name_field() {
        let compact = CreationLayout::new(176.0, 240.0);
        assert_eq!(compact.popup, Some(Rect::new(24.0, 10.0, 128.0, 100.0)));
        assert_eq!(compact.name, Rect::new(69.0, 22.0, 60.0, FIELD_HEIGHT));
        assert_eq!((compact.gender_y, compact.hair_y), (70.0, 100.0));
        assert!(compact.back.right() < compact.create.x);
        assert!(compact.create.right() < 176.0);
        let smallest = CreationLayout::new(128.0, 240.0);
        assert_eq!((smallest.gender_y, smallest.hair_y), (60.0, 80.0));
    }

    #[test]
    fn server_grid_uses_native_columns_and_command_hitbox_spacing() {
        let grid = ServerGrid::new(512.0, 300.0, 4);
        assert_eq!(grid.columns, 3);
        assert_eq!(grid.button(0), Rect::new(135.0, 119.0, 76.0, 24.0));
        assert_eq!(grid.button(3), Rect::new(135.0, 150.0, 76.0, 24.0));
        assert_eq!(ServerGrid::new(512.0, 300.0, 1).columns, 3);
        assert_eq!(ServerGrid::new(243.0, 300.0, 1).columns, 2);
    }

    #[test]
    fn server_arrows_do_not_wrap_rows_or_select_outside_a_partial_row() {
        let grid = ServerGrid::new(512.0, 300.0, 5);
        assert_eq!(grid.navigate(2, GridDirection::Right), 2);
        assert_eq!(grid.navigate(3, GridDirection::Left), 3);
        assert_eq!(grid.navigate(2, GridDirection::Down), 4);
        assert_eq!(grid.navigate(4, GridDirection::Up), 1);
        for count in 0..10 {
            for selected in 0..12 {
                for direction in [
                    GridDirection::Up,
                    GridDirection::Down,
                    GridDirection::Left,
                    GridDirection::Right,
                ] {
                    assert!(
                        ServerGrid::new(320.0, 180.0, count).navigate(selected, direction)
                            <= count.saturating_sub(1)
                    );
                }
            }
        }
    }

    #[test]
    fn account_server_grid_keeps_qltk_two_columns_for_one_or_two_servers() {
        assert_eq!(ServerGrid::accounts(512.0, 300.0, 1).columns, 2);
        assert_eq!(ServerGrid::accounts(512.0, 300.0, 2).button(0).x, 175.0);
        assert_eq!(ServerGrid::accounts(512.0, 300.0, 3).columns, 3);
    }

    #[test]
    fn endpoint_field_matches_the_original_bottom_input_dialog() {
        let layout = EndpointLayout::new(512.0, 300.0);
        assert_eq!(layout.popup, Rect::new(40.0, 197.0, 432.0, 69.0));
        assert_eq!(layout.input, Rect::new(50.0, 238.0, 412.0, FIELD_HEIGHT));
        assert!(layout.input.bottom() <= layout.popup.bottom());
    }

    #[test]
    fn account_editor_keeps_native_170_pixel_popup_without_overlapping_commands() {
        let layout = AccountEditorLayout::new(512.0, 300.0);
        assert_eq!(layout.popup, Rect::new(131.0, 65.0, 250.0, 170.0));
        assert_eq!(layout.username.y, 115.0);
        assert_eq!(layout.password.y, 146.0);
        assert_eq!(layout.server.y, 177.0);
        assert!(layout.server.bottom() <= layout.confirm.y);
        assert!(layout.confirm.bottom() <= layout.popup.bottom());
    }

    #[test]
    fn option_strip_reveals_every_choice_on_narrow_screens() {
        for width in [176.0, 240.0, 320.0, 512.0] {
            let menu = MenuStrip::new(width, 300.0, 4);
            let offset = menu.reveal(3, 0.0);
            assert!(menu.button(3, offset).right() <= menu.viewport.right());
            assert_eq!(menu.reveal(0, offset), 0.0);
            assert_eq!(menu.viewport.bottom(), 298.0);
        }
    }

    #[test]
    fn message_uses_csharp_bottom_alignment_and_screen_width() {
        let layout = MessageLayout::new(512.0, 300.0, 1, 11.0);
        assert_eq!(layout.popup, Rect::new(80.0, 182.0, 352.0, 80.0));
        assert_eq!(layout.confirm.y, 250.0);
        assert_eq!(MessageLayout::wrap_width(320.0), 230.0);
        assert_eq!(MessageLayout::wrap_width(176.0), 136.0);
    }

    #[test]
    fn long_messages_remain_scrollable_instead_of_discarding_lines() {
        let layout = MessageLayout::new(320.0, 180.0, 100, 11.0);
        assert!(layout.popup.y >= 20.0);
        assert!(layout.content_height > layout.content.h);
        assert_eq!(layout.content_height, 1100.0);
    }

    #[test]
    fn native_wrapping_preserves_newlines_and_unbroken_unicode_words() {
        let measure = |value: &str| value.chars().count() as f32;
        assert_eq!(
            wrap_native_text("one two\n\nabcdef", 4.0, measure),
            ["one", "two", "", "abcd", "ef"]
        );
        let value = "Đăngnhậpthấtbạivìtênrấtdài";
        let lines = wrap_native_text(value, 5.0, measure);
        assert_eq!(lines.concat(), value);
        assert!(lines.iter().all(|line| line.chars().count() <= 5));
    }
}
