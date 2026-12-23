//! Game1/RadarScr and Info_RadaScr in the original 200 x 219 coordinate space.
use super::*;
use crate::state::{ItemOptionValue, RadarCardEntry, RadarPortrait};

const SLOTS: [(f32, f32); 5] = [
    (25., 137.),
    (57., 157.),
    (86., 117.),
    (115., 157.),
    (147., 137.),
];
const PAGE_SIZE: usize = SLOTS.len();

pub(super) struct Book {
    index: usize,
    only_active: bool,
    unfiltered_index: usize,
    info: ScrollState,
    last: Option<i16>,
}

impl Default for Book {
    fn default() -> Self {
        Self {
            index: PAGE_SIZE / 2,
            only_active: false,
            unfiltered_index: 0,
            info: ScrollState::default(),
            last: None,
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Filter,
    PageBack,
    PageForward,
    Left,
    Right,
    Select(usize),
    Toggle,
    Close,
}

impl Book {
    fn update<'a>(
        &mut self,
        cards: &'a [RadarCardEntry],
        action: Option<Action>,
    ) -> Vec<(usize, &'a RadarCardEntry)> {
        if matches!(action, Some(Action::Filter)) {
            self.only_active = !self.only_active;
            if self.only_active {
                self.unfiltered_index = self.index;
                self.index = 0;
            } else {
                self.index = self.unfiltered_index;
            }
        }
        let visible: Vec<_> = cards
            .iter()
            .enumerate()
            .filter(|(_, card)| !self.only_active || card.active)
            .collect();
        // Leave the initial center slot intact while the collection is in flight.
        if !visible.is_empty() {
            let end = visible.len() - 1;
            let i = self.index.min(end);
            let start = i / PAGE_SIZE * PAGE_SIZE;
            self.index = match action {
                Some(Action::PageBack) if start > 0 => i - PAGE_SIZE,
                Some(Action::PageForward) if start + PAGE_SIZE <= end => (i + PAGE_SIZE).min(end),
                Some(Action::Left) => i.saturating_sub(1),
                Some(Action::Right) => (i + 1).min(end),
                Some(Action::Select(k)) if k < PAGE_SIZE && start + k <= end => start + k,
                _ => i,
            };
        }
        let selected = visible.get(self.index).map(|(_, card)| card.id);
        if selected != self.last {
            self.last = selected;
            self.info = ScrollState::default();
        }
        visible
    }
}

struct Board {
    origin: Vec2,
    u: f32,
}
impl Board {
    fn new(view: Vec2) -> Self {
        let u = (view.y / 250.).min(view.x / 256.).min(2.75);
        Self {
            origin: (view * 0.5 - vec2(120., 105.) * u).round(),
            u,
        }
    }
    fn action(&self, ui: &UiController) -> Option<Action> {
        if !ui.is_input_enabled() {
            return None;
        }
        let tap = |x, y, w, h| ui.pointer_tapped(self.rect(x, y, w, h));
        if tap(164., 192., 34., 26.) || is_key_pressed(KeyCode::Escape) {
            return Some(Action::Close);
        }
        if tap(0., 192., 80., 26.) || is_key_pressed(KeyCode::Tab) {
            return Some(Action::Filter);
        }
        if tap(83., 192., 72., 26.)
            || is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::KpEnter)
        {
            return Some(Action::Toggle);
        }
        if tap(23., 167., 25., 24.) || is_key_pressed(KeyCode::PageUp) {
            return Some(Action::PageBack);
        }
        if tap(152., 167., 25., 24.) || is_key_pressed(KeyCode::PageDown) {
            return Some(Action::PageForward);
        }
        if is_key_pressed(KeyCode::Left) {
            return Some(Action::Left);
        }
        if is_key_pressed(KeyCode::Right) {
            return Some(Action::Right);
        }
        SLOTS
            .iter()
            .position(|&(x, y)| tap(x - 1., y - 1., 30., 30.))
            .map(Action::Select)
    }
    fn at(&self, x: f32, y: f32) -> Vec2 {
        self.origin + vec2(x, y) * self.u
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let p = self.at(x, y);
        Rect::new(p.x, p.y, w * self.u, h * self.u)
    }
    fn image(&self, assets: &mut AssetStore, index: usize, x: f32, y: f32) {
        self.frame(assets, index, x, y, 0, 1)
    }
    fn frame(
        &self,
        assets: &mut AssetStore,
        index: usize,
        x: f32,
        y: f32,
        frame: usize,
        count: usize,
    ) {
        let Some(img) = assets.game_texture(&format!("radar/{index}")) else {
            return;
        };
        let p = self.at(x, y);
        let h = img.texture.height() / count as f32;
        draw_texture_ex(
            &img.texture,
            p.x,
            p.y,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(0., frame as f32 * h, img.texture.width(), h)),
                dest_size: Some(vec2(img.width(), img.height() / count as f32) * self.u),
                ..Default::default()
            },
        );
    }
    fn caption(&self, ui: &UiController, value: &str, x: f32, y: f32, pt: f32, c: Color) {
        text(ui, value, self.at(x, y), pt * self.u, true, c, 2);
    }
}
fn portrait(
    b: &Board,
    ui: &UiController,
    c: &RadarCardEntry,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    tick: u64,
) {
    let frame = (tick / 10 % 2) as usize;
    let pos = b.at(80., 83.);
    clip(ui, Some(b.rect(45., 43., 72., 67.)));
    draw_ellipse(
        pos.x,
        b.at(0., 105.).y,
        22. * b.u,
        3. * b.u,
        0.,
        Color::new(0., 0., 0., 0.37),
    );
    if c.id == 1142 {
        // The legacy 1236/1237/1238 outfit maps to an unrelated costume in this client.
        // Reuse Namec's four-frame aura for the large Rada portrait.
        if !draw_frame_image_scaled(
            assets,
            net,
            "aura_1_0",
            (tick / 5) as usize,
            pos.x,
            b.at(0., 108.).y,
            0.72 * b.u,
            true,
            true,
        ) {
            draw_ui_icon(ui, assets, net, c.icon_id, b.rect(60., 49., 40., 40.));
        }
    } else if let RadarPortrait::Mob(id) = c.portrait {
        let mut drawn = false;
        if let Ok(id) = u8::try_from(id) {
            if let Some(s) = assets.get_or_load_mob(id) {
                let (mut left, mut top, mut right, mut bottom) =
                    (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for piece in s.data.frames.iter().take(2).flatten() {
                    if let Some(r) = s.data.region(piece.image_id) {
                        let (x, y) = piece.offset(r, false);
                        left = left.min(x);
                        top = top.min(y);
                        right = right.max(x + f32::from(r.width));
                        bottom = bottom.max(y + f32::from(r.height));
                    }
                }
                if right > left && bottom > top {
                    let scale = b.u * (50. / (bottom - top)).min(2.1).min(60. / (right - left));
                    drawn = draw_composite_sprite(
                        s,
                        frame.min(s.data.frames.len().saturating_sub(1)),
                        pos.x - (left + right) * scale * 0.5,
                        b.at(0., 105.).y - bottom * scale,
                        scale,
                        false,
                    )
                    .is_some();
                }
            } else if assets.take_missing_mob_request(id) {
                let _ = net.send(build_request_mob_template(id));
            }
        }
        if !drawn {
            draw_ui_icon(ui, assets, net, c.icon_id, b.rect(60., 49., 40., 40.));
        }
    } else if let RadarPortrait::Character {
        head: id,
        body,
        leg,
        ..
    } = c.portrait
    {
        let (left, right, top, bot) =
            character_sprite_logical_bounds(assets, id, body, leg).unwrap_or((-14., 14., -42., 0.));
        let scale = b.u
            * (59. / (bot - top).max(1.))
                .min(60. / (right - left).max(1.))
                .min(1.5);
        draw_character_sprite_scaled(
            assets,
            net,
            pos.x - (left + right) * 0.5 * scale,
            b.at(0., 105.).y - bot * scale,
            scale,
            1,
            frame,
            id,
            body,
            leg,
        );
    }
    clip(ui, None);
}
fn details(
    b: &Board,
    ui: &mut UiController,
    state: &GameState,
    c: &RadarCardEntry,
    assets: &mut AssetStore,
) {
    rounded(
        b.rect(119.5, 29.5, 121., 86.),
        6. * b.u,
        Color::new(0.02, 0.13, 0.02, 0.92),
    );
    b.image(assets, 18, 119., 29.);
    let u = b.u;
    let area = b.rect(124., 33., 111., 79.6);
    let font_size = 6.25 * u;
    let mut rows = Vec::new();
    for ln in lines(ui, &c.info, 107. * u, font_size, false) {
        rows.push((ln, WHITE, false));
    }
    rows.push((String::new(), WHITE, false));
    for opt in &c.options {
        let label = match opt.required_level {
            0 => "Mở khóa".to_string(),
            level => format!("Cấp {level}"),
        };
        let desc = state
            .format_option(&ItemOptionValue {
                option_id: opt.option_id,
                param: opt.param.max(0) as u16,
            })
            .replace('+', " +")
            .replace("  +", " +");
        let active = c.active && c.level == opt.required_level as i8;
        let available = c.level >= opt.required_level as i8 && c.level > 0;
        let col = if active {
            rgb(0x9cff61)
        } else if available {
            rgb(0xffe883)
        } else {
            rgb(0xff9888)
        };
        for line in lines(
            ui,
            &format!("{label}  ·  {desc}"),
            107. * u,
            font_size,
            true,
        ) {
            rows.push((line, col, true));
        }
    }
    let h = 8.75_f32.min(79.4 / (rows.len().clamp(1, 10) as f32)) * u;
    let total = h * rows.len() as f32;
    let ev = input(ui, false);
    let scroll = &mut ui.panel_ui.radar_book.info;
    let _ = scroll.update(area, total, false, ev);
    let offset = scroll.offset;
    clip(ui, Some(area));
    let inset = (area.h - total).max(0.) * 0.45;
    for (i, (line, col, bold)) in rows.into_iter().enumerate() {
        let y = area.y + inset + h * i as f32 - offset;
        if line.is_empty() {
            draw_line(
                area.x + 5. * u,
                y + 4. * u,
                area.right() - 5. * u,
                y + 4. * u,
                1.,
                Color::new(0.8, 1., 0.8, 0.65),
            );
        } else {
            text(
                ui,
                &line,
                vec2(area.center().x - u, y),
                font_size,
                bold,
                col,
                2,
            );
        }
    }
    if total > area.h {
        let ht = area.h * area.h / total;
        let t = offset / (total - area.h);
        rounded(
            Rect::new(area.right() - 1.3 * u, area.y, 1.3 * u, area.h),
            u,
            rgb(0x153915),
        );
        rounded(
            Rect::new(
                area.right() - 1.3 * u,
                area.y + (area.h - ht) * t,
                1.3 * u,
                ht,
            ),
            u,
            rgb(0x91d760),
        );
    }
    clip(ui, None);
}
pub(super) fn draw(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    ui.pointer_captured.set(true);
    let view = ui.view_size();
    draw_rectangle(0., 0., view.x, view.y, Color::new(0.01, 0.025, 0.06, 0.50));
    let b = Board::new(view);
    let u = b.u;
    let action = b.action(ui);
    if matches!(action, Some(Action::Close)) {
        state.active_panel = ActivePanel::None;
        ui.panel_ui.closed();
        return;
    }
    let book = &mut ui.panel_ui.radar_book;
    let cards = book.update(&state.radar_cards, action);
    let only = book.only_active;
    let i = book.index;
    let page = if cards.is_empty() { 0 } else { i / PAGE_SIZE };
    let pages = cards.len().div_ceil(PAGE_SIZE).max(1);
    let focus = cards.get(i).map(|&(_, c)| c);
    b.image(assets, 0, 0., 0.);
    let unlocked = state.radar_cards.iter().filter(|c| c.level > 0).count();
    let all = state.radar_cards.len();
    b.image(assets, 20, 75., -8.);
    if unlocked > 0 {
        clip(
            ui,
            Some(b.rect(88., -3., 34. * unlocked as f32 / all.max(1) as f32, 3.)),
        );
        b.image(assets, 21, 88., -3.);
        clip(ui, None);
    }
    b.caption(
        ui,
        &format!("{unlocked}/{all}"),
        100.,
        8.2,
        5.6,
        rgb(0xc7ffd3),
    );
    if let Some(c) = focus {
        let title = if c.level > 0 {
            format!("Lv.{}  {}", c.level, c.name)
        } else {
            c.name.clone()
        };
        let title_sz = 8.5_f32.min(131. / width(ui, &title, 8.5 * u, true).max(1.) * 8.5 * u);
        b.caption(ui, &title, 100., 17.7, title_sz, rgb(0x172514));
        b.caption(ui, &title, 100., 17., title_sz, rgb(0xffed40));
        text(
            ui,
            &format!("No. {:02}", cards[i].0 + 1),
            b.at(31., 27.),
            6.7 * u,
            true,
            WHITE,
            0,
        );
        b.image(assets, 22, 36., 39.);
        let h = if c.level >= 2 {
            70.
        } else {
            70. * f32::from(c.amount.min(c.max_amount)) / f32::from(c.max_amount.max(1))
        };
        if h > 0. {
            clip(ui, Some(b.rect(36., 109. - h, 7., h)));
            b.image(assets, 19, 36., 39.);
            clip(ui, None);
        }
        b.image(assets, 7 + c.rank.clamp(0, 6) as usize, 48., 39.);
        portrait(&b, ui, c, assets, net, state.simulation_tick);
        let status = if c.level >= 2 {
            "Tối đa".to_string()
        } else {
            format!("{}/{}", c.amount, c.max_amount)
        };
        b.caption(ui, &status, 47., 110., 6.4, WHITE);
        details(&b, ui, state, c, assets);
    } else {
        b.caption(
            ui,
            if only && !state.radar_cards.is_empty() {
                "Chưa dùng thẻ nào"
            } else {
                "Đang tải thẻ…"
            },
            100.,
            60.,
            8.,
            WHITE,
        );
    }
    let bob = (state.simulation_tick as f32 * 0.15).sin();
    if page > 0 {
        b.image(assets, 1, 34. + bob, 177.);
    }
    if page + 1 < pages {
        b.image(assets, 2, 159. - bob, 177.);
    }
    for (slot, (x, y0)) in SLOTS.into_iter().enumerate() {
        let selected = focus.is_some() && i % PAGE_SIZE == slot;
        let y = if selected { y0 - 10. + bob } else { y0 };
        if let Some((_, c)) = cards.get(page * PAGE_SIZE + slot) {
            b.frame(assets, 17, x, y, c.rank.clamp(0, 6) as usize, 9);
            draw_ui_icon(ui, assets, net, c.icon_id, b.rect(x + 2., y + 2., 24., 24.));
            if c.level <= 0 {
                b.image(assets, 5, x, y);
            }
            if c.active {
                b.frame(assets, 17, x, y, 8, 9);
            }
            if selected {
                b.frame(assets, 17, x, y, 7, 9);
                b.image(assets, 4, x + 10., y + 29.);
            }
            if c.level >= 2 {
                b.frame(
                    assets,
                    23,
                    x + 17.,
                    y,
                    ((state.simulation_tick / 4) % 6) as usize,
                    6,
                );
            }
        } else {
            b.frame(assets, 3, x - 1., y - 1., 0, 2);
        }
    }
    b.caption(
        ui,
        &format!("{}/{}", page + 1, pages),
        100.,
        176.,
        7.2,
        WHITE,
    );
    b.image(assets, 16, 12., 197.);
    b.image(assets, 6, 92., 197.);
    if let Some(c) = focus.filter(|c| c.level > 0) {
        let r = b.rect(92., 197., 17., 17.);
        if let Some(button) = assets.game_texture("radar/14") {
            draw_texture_ex(
                &button.texture,
                r.x,
                r.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(r.size()),
                    flip_y: c.active,
                    ..Default::default()
                },
            );
        }
    }
    b.image(assets, 15, 172., 197.);
    let ink = rgb(0x2d4233);
    b.caption(
        ui,
        if only {
            "Tất cả"
        } else {
            "Thẻ đang dùng"
        },
        53.,
        201.,
        6.9,
        ink,
    );
    let label = match focus {
        Some(c) if c.active => "Bỏ dùng",
        Some(c) if c.level > 0 => "Dùng",
        Some(_) => "Chưa mở",
        None if state.radar_cards.is_empty() => "Tải lại",
        None => "",
    };
    b.caption(
        ui,
        label,
        131.,
        201.,
        6.9,
        if focus.is_some_and(|c| c.active) {
            rgb(0x942d1c)
        } else {
            ink
        },
    );
    if matches!(action, Some(Action::Toggle))
        && let Some(request) = card_request(focus, state.radar_cards.is_empty())
        && !net.send(request)
    {
        state.modal_notice = Some("Không gửi được yêu cầu Rada. Vui lòng thử lại.".to_owned());
    }
}

fn card_request(
    focus: Option<&RadarCardEntry>,
    empty_collection: bool,
) -> Option<nro_protocol::Message> {
    match focus {
        Some(card) if card.level > 0 => Some(build_radar_toggle(card.id)),
        None if empty_collection => Some(build_radar_open()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collection() -> Vec<RadarCardEntry> {
        (1..=18)
            .map(|id| RadarCardEntry {
                id,
                icon_id: id,
                rank: 0,
                amount: 0,
                max_amount: 10,
                portrait: RadarPortrait::Mob(id),
                name: String::new(),
                info: String::new(),
                level: 1,
                active: id == 18,
                options: vec![],
            })
            .collect()
    }

    #[test]
    fn pages_keep_the_slot_and_clamp_at_the_last_real_card() {
        let mut book = Book::default();
        let cards = collection();
        assert!(book.update(&[], None).is_empty());
        book.update(&cards, None);
        assert_eq!(book.last, Some(3));
        book.info.set_offset(60.);
        for (action, id) in [
            (Action::Select(4), 5),
            (Action::PageForward, 10),
            (Action::PageForward, 15),
            (Action::PageForward, 18),
            (Action::Select(3), 18),
            (Action::Right, 18),
            (Action::PageForward, 18),
            (Action::PageBack, 13),
            (Action::Select(0), 11),
            (Action::Left, 10),
        ] {
            book.update(&cards, Some(action));
            assert_eq!(book.last, Some(id));
            assert_eq!(book.info.offset, 0.);
        }
        book.update(&cards[..1], None);
        assert_eq!(book.last, Some(1));
    }

    #[test]
    fn removing_the_active_card_clears_the_filter_view_without_losing_the_full_page() {
        let mut cards = collection();
        let mut book = Book::default();
        book.update(&cards, Some(Action::PageForward));
        let filtered = book.update(&cards, Some(Action::Filter));
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].0, 17);
        assert_eq!(book.last, Some(18));
        cards[17].active = false;
        assert!(book.update(&cards, None).is_empty());
        assert_eq!(book.last, None);
        assert!(card_request(None, false).is_none());
        book.update(&cards, Some(Action::Filter));
        assert_eq!(book.last, Some(8));
    }

    #[test]
    fn only_unlocked_cards_send_a_toggle_and_empty_collections_can_retry() {
        let mut cards = collection();
        assert_eq!(card_request(None, true), Some(build_radar_open()));
        for level in [-1, 0, 1, 2] {
            cards[0].level = level;
            assert_eq!(
                card_request(Some(&cards[0]), false),
                (level > 0).then(|| build_radar_toggle(1))
            );
        }
        assert_eq!(
            card_request(Some(&cards[17]), false),
            Some(build_radar_toggle(18))
        );
    }
}
