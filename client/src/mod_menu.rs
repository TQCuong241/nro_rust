//! Mod settings, laid out in the unified menu's 1056 x 594 content rectangle.
use super::*;

use super::menu_art::{Desk, Paint, GOLD, ORANGE, GREEN, BLUE, RED, SAND, BROWN, box_at, shade};

const LEFT: f32 = 264.;
const X: f32 = 296.;
const W: f32 = 740.;
const COL: f32 = 363.;
const RIGHT: f32 = X + W - COL;

impl Desk<'_> {
    fn title(&mut self, n: i16, y: f32, title: &str) {
        self.icon(418 + n, X + 14., y, 25.);
        self.label(title, X + 35., y, 22., W - 50., 0x733306, 0);
        let len = width_with_font(title, 22. * self.u, font(self.ui, true)) / self.u;
        let start = X + 48. + len;
        if start < X + W - 10. {
            self.line(start, y + 1.5, X + W - 4., y + 1.5, 2., 0xfff9dc);
            self.line(start, y, X + W - 4., y, 1.6, 0xd4a063);
            self.circle(X + W - 3., y, 2.8, 0xc18545);
        }
    }
    fn press(&mut self, a: Rect) -> bool {
        let r = self.r(a);
        mod_control_activated(self.ui, r)
    }
    fn button(&mut self, a: Rect, t: &str, paint: Paint, sz: f32) -> bool {
        let hover = self.ui.capture_pointer(self.r(a));
        self.button_face(a, paint, hover);
        self.button_text(a, t, paint, sz);
        self.press(a)
    }
    fn scene(&mut self, state: &GameState) {
        let scene = box_at(10., 10., 244., 149.);
        self.fill(scene, 6., 0x733b13);
        let window = inset(scene, 2.);
        clip(self.ui, Some(self.r(window)));
        self.layer("bg/b24", box_at(12., 3., 240., 92.));
        self.layer("bg/b22", box_at(12., 84., 240., 42.));
        self.layer("bg/b21", box_at(12., 83., 240., 38.));
        self.layer("bg/b20", box_at(12., 105., 240., 126.));
        self.layer("bg/b11", box_at(-100., 16., 145., 125.));
        let c = &state.player;
        let (l, r, t, b) = character_sprite_logical_bounds(self.assets, c.head, c.body, c.leg)
            .unwrap_or((-14., 14., -42., 0.));
        let scale = self.u * (104. / (b - t).max(1.)).min(92. / (r - l).max(1.)).min(2.6);
        let pos = self.p(70., 137.);
        draw_ellipse(
            pos.x,
            pos.y,
            33. * self.u,
            5. * self.u,
            0.,
            Color::new(0.23, 0.10, 0.01, 0.33),
        );
        draw_character_sprite_scaled(
            self.assets,
            self.net,
            pos.x - (l + r) * scale * 0.5,
            pos.y - b * scale,
            scale,
            1,
            ((state.simulation_tick / 14) % 2) as usize,
            c.head,
            c.body,
            c.leg,
        );
        let tag = box_at(113., 49., 131., 66.);
        draw_rounded_solid_mesh(self.r(tag), 8. * self.u, Color::from_rgba(34, 39, 44, 193));
        self.label(&c.name, 178.5, 68., 21., 119., 0xffee83, 2);
        self.line(125., 83., 232., 83., 1., 0xb0b9a0);
        self.label(
            &format!("SM  {}", format_compact_vi(c.power)),
            178.5,
            99.,
            16.,
            117.,
            0xffffff,
            2,
        );
        clip(self.ui, None);
    }
    fn side(&mut self, state: &mut GameState) {
        self.panel(box_at(0., 0., LEFT, 594.), 0xf3d09a);
        self.scene(state);
        let tabs = [
            ("Tự động", 12834),
            ("Vật phẩm", 12846),
            ("Map & Boss", 5428),
            ("Hiệu năng", 12185),
            ("Giao diện", 11493),
        ];
        let active = state.mod_config.mod_tab.min(4);
        let keyboard = &mut self.ui.panel_ui.unified.keyboard;
        let focused = keyboard.register(SUBTABS, tabs.len(), active);
        let activate = keyboard.activate;
        for (k, (name, icon)) in tabs.into_iter().enumerate() {
            let a = box_at(11., 170. + k as f32 * 67., 242., 60.);
            let r = self.r(a);
            let hover = self.ui.capture_pointer(r);
            let live = active == k;
            if live {
                self.button_face(a, ORANGE, hover);
            } else if hover {
                self.fill(a, 8., 0xffeabc);
            }
            if k < 4 && !live && active != k + 1 {
                self.line(22., a.bottom() + 3., 242., a.bottom() + 3., 1.3, 0xd4a260);
                self.line(22., a.bottom() + 4.4, 242., a.bottom() + 4.4, 1., 0xffedbe);
            }
            let y = a.center().y - 1.;
            self.icon(icon, 44., y, 37.);
            if live {
                self.label(name, 78., y + 2., 22., 138., 0x923606, 0);
            }
            self.label(
                name,
                78.,
                y,
                22.,
                138.,
                if live { 0xffffff } else { BROWN },
                0,
            );
            let arrow = if live { 0xfff8d3 } else { 0xb27a43 };
            self.line(227., y - 6., 233., y, 3.5, arrow);
            self.line(227., y + 6., 233., y, 3.5, arrow);
            if focused == Some(k) {
                draw_keyboard_focus(r);
            }
            if self.ui.pointer_tapped(r) || (activate && focused == Some(k)) {
                state.mod_config.mod_tab = k;
                self.ui.panel_ui.mod_discard_set_picker = false;
                self.ui.panel_ui.list = ScrollState::default();
            }
        }
        self.line(14., 512., 250., 512., 2., 0xb9753c);
        self.line(14., 514., 250., 514., 2., 0xffe3b1);
        let a = box_at(13., 527., 238., 53.);
        let hover = self.ui.capture_pointer(self.r(a));
        let enabled = state.mod_config.any_auto_active() || state.auto_stat.is_some();
        self.button_face(
            a,
            if enabled {
                RED
            } else {
                Paint(0x78271b, 0xef8465, 0xcd4832, 0xa12d1f)
            },
            hover,
        );
        self.circle(56., 552., 14., 0x942e22);
        self.circle(56., 552., 12.2, 0xfff0ce);
        self.fill(box_at(50.5, 546.5, 11., 11.), 1.5, 0xc03222);
        self.button_text(box_at(70., 527., 162., 53.), "Tắt hết Auto", RED, 21.);
        if self.press(a) {
            stop_all(state);
        }
    }

    fn toggle(&mut self, a: Rect, id: i16, title: &str, hotkey: Option<&str>, on: bool) -> bool {
        if self.ui.capture_pointer(self.r(a)) {
            self.fill(inset(a, 2.), 6., 0xffe4ac);
        }
        let x = a.x;
        let y = a.center().y;
        self.icon(id, x + 30., y, 30.);
        let right = a.right() - 15.;
        let switch = box_at(right - 81., y - 15., 81., 30.);
        let end = if let Some(key) = hotkey {
            let w = (key.len() as f32 * 8.5 + 15.).max(25.);
            let keycap = box_at(switch.x - w - 11., y - 12., w, 24.);
            self.fill(keycap, 4., 0xbb8a50);
            self.fill(inset(keycap, 1.5), 3., 0xfffcee);
            self.fill(inset(keycap, 3.), 2., 0xf4dfb9);
            self.label(key, keycap.center().x, y, 15., w - 4., 0x865124, 2);
            keycap.x - 6.
        } else {
            switch.x - 8.
        };
        self.label(title, x + 56., y, 19.6, end - x - 56., BROWN, 0);
        let (edge, hi, low) = if on {
            (0x286421, 0x3d9628, 0x63c842)
        } else {
            (0x93704d, 0xb59874, 0xc8ac88)
        };
        self.fill(switch, 15., edge);
        shade(self.r(inset(switch, 1.7)), 14. * self.u, rgb(hi), rgb(low));
        let circle_x = if on { right - 15.7 } else { switch.x + 15.7 };
        self.circle(circle_x, y + 0.4, 12.6, edge);
        self.circle(circle_x, y - 0.4, 11.8, 0xfffef4);
        shade(
            self.r(box_at(circle_x - 10.7, y - 11.1, 21.4, 21.4)),
            11. * self.u,
            WHITE,
            rgb(0xfce5b8),
        );
        let txt_x = if on { switch.x + 27. } else { right - 27. };
        if on {
            self.label("Bật", txt_x, y + 1.4, 16.6, 40., 0x286421, 2);
        }
        self.label(
            if on { "Bật" } else { "Tắt" },
            txt_x,
            y,
            16.6,
            40.,
            if on { 0xffffff } else { 0x4f351e },
            2,
        );
        self.press(a)
    }

    fn rows<const N: usize>(
        &mut self,
        y: f32,
        h: f32,
        rows: [(bool, &str, Option<&str>, i16); N],
    ) -> Option<usize> {
        let count = N.div_ceil(2);
        self.well(box_at(X, y, W, h));
        let step = (h - 8.) / count as f32;
        let mut hit = None;
        self.line(X + W / 2., y + 10., X + W / 2., y + h - 10., 1.5, 0xe4bc87);
        for i in 1..count {
            let dy = y + 4. + step * i as f32;
            for x in [X, RIGHT] {
                self.line(x + 12., dy, x + COL - 12., dy, 1.3, 0xe6c896);
            }
        }
        for (i, (v, title, key, icon)) in rows.into_iter().enumerate() {
            let x = if i % 2 == 0 { X + 4. } else { RIGHT - 4. };
            let a = box_at(x, y + 4. + (i / 2) as f32 * step, COL, step);
            if self.toggle(a, icon, title, key, v) {
                hit = Some(i);
            }
        }
        hit
    }
    fn meter(
        &mut self,
        x: f32,
        y: f32,
        title: &str,
        value: u8,
        step: u8,
        cap: u8,
        paint: Paint,
    ) -> Option<u8> {
        let a = box_at(x, y, COL, 66.);
        self.well(a);
        let xx = x + 69.;
        let ww = COL - 138.;
        let color = paint.0;
        self.label(title, xx, y + 21., 18., ww - 57., color, 0);
        self.label(&format!("{value}%"), xx + ww, y + 21., 18., 55., color, 1);
        let bar = box_at(xx, y + 38., ww, 13.);
        self.fill(bar, 6.5, 0x774422);
        self.fill(inset(bar, 1.6), 5., 0xd7ba8a);
        if value > 0 {
            let w = (ww - 3.2) * f32::from(value) / 100.;
            shade(
                self.r(box_at(xx + 1.6, y + 39.6, w, 9.8)),
                5. * self.u,
                rgb(paint.1),
                rgb(paint.2),
            );
        }
        let dec = self.button(
            box_at(x + 9., y + 10., 49., 47.),
            &format!("-{step}"),
            SAND,
            19.,
        );
        let inc = self.button(
            box_at(a.right() - 58., y + 10., 49., 47.),
            &format!("+{step}"),
            SAND,
            19.,
        );
        if dec {
            Some(value.saturating_sub(step))
        } else if inc {
            Some(value.saturating_add(step).min(cap))
        } else {
            None
        }
    }
    fn auto(&mut self, state: &mut GameState) {
        self.title(1, 31., "Chế độ nhanh");
        let mut dirty = false;
        for (i, (lbl, id, paint)) in [
            ("Treo Farm", 930, GOLD),
            ("Săn Boss", 17517, RED),
            ("Max FPS", 13032, BLUE),
        ]
        .into_iter()
        .enumerate()
        {
            let a = box_at(X + i as f32 * 251., 55., 238., 67.);
            let hover = self.ui.capture_pointer(self.r(a));
            self.button_face(a, paint, hover);
            self.icon(id, a.x + 49., a.center().y - 1., 50.);
            self.button_text(box_at(a.x + 75., a.y, a.w - 89., a.h), lbl, paint, 23.);
            if self.press(a) {
                match i {
                    0 => state.mod_config.apply_profile_farm(),
                    1 => state.mod_config.apply_profile_boss(),
                    _ => state.mod_config.apply_profile_max_fps(),
                }
                dirty = true;
                state.push_info_toast(format!("Đã bật {lbl}"));
            }
        }
        self.title(2, 152., "Chiến đấu & nhặt đồ");
        let c = &mut state.mod_config;
        let revive = match c.auto_revive_mode {
            1 => "Hồi sinh về nhà",
            2 => "Hồi sinh bằng ngọc",
            _ if c.auto_revive => "Hồi sinh bằng ngọc",
            _ => "Tự hồi sinh",
        };
        let list = [
            (c.auto_attack, "Tàn sát", Some("T"), 2754),
            (c.dich_chuyen_pem, "Dịch chuyển", None, 2274),
            (c.auto_ak, "Tự đánh", Some("A"), 4656),
            (c.auto_skill_rotation, "Xoay chiêu", None, 7852),
            (c.auto_pick, "Tự nhặt", Some("N"), 9432),
            (c.pick_only_mine, "Chỉ nhặt đồ mình", None, 12845),
            (c.auto_revive || c.auto_revive_mode > 0, revive, None, 2755),
            (c.auto_dodge_boss, "Né Boss", None, 4812),
            (c.avoid_super_mob, "Né siêu quái", None, 8935),
            (c.auto_reconnect, "Tự kết nối", None, 2295),
        ];
        if let Some(i) = self.rows(174., 287., list) {
            dirty |= !matches!(i, 0 | 2 | 4);
            match i {
                0 => c.auto_attack = !c.auto_attack,
                1 => c.dich_chuyen_pem = !c.dich_chuyen_pem,
                2 => c.auto_ak = !c.auto_ak,
                3 => c.auto_skill_rotation = !c.auto_skill_rotation,
                4 => c.auto_pick = !c.auto_pick,
                5 => c.pick_only_mine = !c.pick_only_mine,
                6 => {
                    c.auto_revive_mode = (c.auto_revive_mode + 1) % 3;
                    c.auto_revive = c.auto_revive_mode > 0;
                }
                7 => c.auto_dodge_boss = !c.auto_dodge_boss,
                8 => c.avoid_super_mob = !c.avoid_super_mob,
                _ => c.auto_reconnect = !c.auto_reconnect,
            }
        }
        self.title(3, 488., "Tự ăn đậu");
        if let Some(v) = self.meter(X, 510., "Ngưỡng HP", c.auto_bean_hp_percent, 5, 95, RED) {
            c.auto_bean_hp_percent = v;
            dirty = true;
        }
        if let Some(v) = self.meter(
            RIGHT,
            510.,
            "Ngưỡng KI",
            c.auto_bean_mp_percent,
            5,
            95,
            BLUE,
        ) {
            c.auto_bean_mp_percent = v;
            dirty = true;
        }
        if dirty {
            crate::rms::save_mod_prefs(c);
        }
    }
}

fn stop_all(state: &mut GameState) {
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
pub(super) fn draw(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    card: Rect,
    u: f32,
) {
    let mut d = Desk {
        ui,
        assets,
        net,
        origin: card.point(),
        u,
    };
    d.side(state);
    d.panel(box_at(276., 0., 780., 594.), 0xffe6b9);
    match state.mod_config.mod_tab {
        1 => d.items(state),
        2 => d.travel(state),
        3 => d.performance(state),
        4 => d.appearance(state),
        _ => d.auto(state),
    }
}

impl Desk<'_> {
    fn travel(&mut self, state: &mut GameState) {
        self.title(1, 32., "Di chuyển nhanh");
        let destination = state.mod_config.xmap_target;
        let status =
            destination.map_or_else(|| "Xmap đã tắt".to_owned(), |m| format!("Hủy Xmap #{m}"));
        for (n, (label, icon, kind)) in [
            ("Xmap  (X)", 5428, GOLD),
            ("Đổi khu", 2274, BLUE),
            (
                status.as_str(),
                1031,
                if destination.is_some() { RED } else { SAND },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let a = box_at(X + n as f32 * 251., 55., 238., 55.);
            let hover = self.ui.capture_pointer(self.r(a));
            self.button_face(a, kind, hover);
            self.icon(icon, a.x + 34., a.center().y - 2., 35.);
            self.button_text(box_at(a.x + 53., a.y, 171., a.h), label, kind, 20.);
            if self.press(a) {
                match n {
                    0 => state.active_panel = ActivePanel::Xmap,
                    1 => toggle_panel(state, self.net, ActivePanel::ZoneList),
                    _ if destination.is_some() => {
                        crate::xmap::finish_xmap(state, Some("Đã hủy Xmap".to_owned()))
                    }
                    _ => {}
                }
            }
        }
        for (i, (t, dir)) in [("Trái  (J)", 0u8), ("Giữa  (K)", 2), ("Phải  (L)", 1)]
            .into_iter()
            .enumerate()
        {
            if self.button(box_at(X + i as f32 * 251., 119., 238., 45.), t, SAND, 19.) {
                state.active_panel = ActivePanel::None;
                crate::xmap::load_map(state, self.net, dir);
                return;
            }
        }
        self.title(2, 193., "Hỗ trợ Boss");
        let c = &mut state.mod_config;
        let rows = [
            (c.show_boss_line, "Đường tới Boss", None, 12834),
            (c.show_boss_notify, "Báo Boss", None, 17517),
            (c.show_zone_chars, "Danh sách khu", None, 1031),
            (c.lock_position, "Khóa vị trí", Some("kv"), 12845),
            (c.pick_mob.vuot_dia_hinh, "Vượt địa hình", Some("vdh"), 13032),
            (c.auto_goback, "Tự quay lại", Some("gb"), 2274),
            (c.auto_empty_zone, "Đổi khu vắng", None, 1088),
        ];
        if let Some(i) = self.rows(215., 225., rows) {
            match i {
                0 => c.show_boss_line = !c.show_boss_line,
                1 => c.show_boss_notify = !c.show_boss_notify,
                2 => c.show_zone_chars = !c.show_zone_chars,
                3 => {
                    c.lock_position = !c.lock_position;
                    if c.lock_position {
                        c.lock_x = state.player.x;
                        c.lock_y = state.player.y;
                    }
                }
                4 => c.pick_mob.vuot_dia_hinh = !c.pick_mob.vuot_dia_hinh,
                5 => {
                    c.auto_goback = !c.auto_goback;
                    if c.auto_goback && c.goback_map_id.is_none() {
                        c.goback_map_id = Some(state.map.map_id);
                        c.goback_zone_id = Some(state.map.zone_id);
                        c.goback_x = Some(state.player.x);
                        c.goback_y = Some(state.player.y);
                        c.goback_auto_farm = c.auto_attack;
                        c.goback_auto_pick = c.auto_pick;
                    }
                }
                _ => c.auto_empty_zone = !c.auto_empty_zone,
            }
            if !matches!(i, 3 | 5) {
                crate::rms::save_mod_prefs(c);
            }
        }
        let lock = if c.lock_position {
            format!("Đã khóa tại ({}, {})", c.lock_x, c.lock_y)
        } else {
            "Chưa khóa vị trí".to_owned()
        };
        self.icon(2326, RIGHT + 27., 409., 29.);
        self.label(&lock, RIGHT + 53., 409., 18., 290., 0x865322, 0);
        self.title(3, 468., "Vị trí hiện tại");
        let outer = box_at(X, 489., W, 87.);
        self.well(outer);
        let crop = box_at(X + 5., 494., 180., 77.);
        clip(self.ui, Some(self.r(crop)));
        if state.map.bg_id == 3 {
            self.layer("bg/b32", crop);
            self.layer("bg/b31", box_at(X, 526., 200., 49.));
            self.layer("bg/b30", box_at(X + 26., 500., 129., 86.));
        } else {
            self.fill(crop, 5., 0xf7ddb0);
            self.icon(5428, X + 95., 532., 68.);
        }
        clip(self.ui, None);
        self.label(&state.map.map_name, X + 206., 518., 23., 282., 0x2d6725, 0);
        self.label(
            &format!(
                "Bản đồ #{}   •   Khu {}",
                state.map.map_id, state.map.zone_id
            ),
            X + 206.,
            548.,
            18.,
            280.,
            0x85532d,
            0,
        );
        self.line(X + 499., 506., X + 499., 558., 1.5, 0xe0bc83);
        self.label("Tọa độ", X + 620., 518., 17., 200., 0x955823, 2);
        self.label(
            &format!("X {}    Y {}", state.player.x, state.player.y),
            X + 620.,
            546.,
            21.,
            205.,
            BROWN,
            2,
        );
    }

    fn performance(&mut self, state: &mut GameState) {
        let c = &mut state.mod_config;
        self.title(1, 32., "Tốc độ game");
        for (i, n) in [1.0_f32, 1.5, 2., 3., 4.].into_iter().enumerate() {
            let on = (c.game_speed - n).abs() < 0.05;
            if self.button(
                box_at(X + 150. * i as f32, 55., 140., 53.),
                &format!("{n:.1}x"),
                if on { GREEN } else { SAND },
                22.,
            ) {
                c.game_speed = n;
            }
        }
        self.title(2, 139., "Đồ họa & FPS");
        let mut dirty = false;
        let list = [
            (c.enhanced_combat_fx, "Hiệu ứng VIP", None, 12185),
            (c.reduce_effects, "Giảm hiệu ứng", None, 9650),
            (c.hide_background, "Ẩn hình nền", None, 12953),
            (c.hide_other_players, "Ẩn người chơi", None, 9973),
            (self.assets.low_graphics, "Đồ họa thấp", None, 11793),
            (c.show_fps, "Hiện FPS", None, 11493),
        ];
        if let Some(i) = self.rows(162., 193., list) {
            dirty = i != 4;
            match i {
                0 => c.enhanced_combat_fx = !c.enhanced_combat_fx,
                1 => c.reduce_effects = !c.reduce_effects,
                2 => c.hide_background = !c.hide_background,
                3 => c.hide_other_players = !c.hide_other_players,
                4 => {
                    self.assets.low_graphics = !self.assets.low_graphics;
                    crate::rms::save_low_graphics(self.assets.low_graphics);
                }
                _ => c.show_fps = !c.show_fps,
            }
        }
        self.title(3, 384., "Âm thanh");
        if let Some(v) = self.meter(X, 407., "Nhạc nền", c.bgm_volume, 10, 100, ORANGE) {
            c.bgm_volume = v;
            dirty = true;
        }
        if let Some(v) = self.meter(RIGHT, 407., "Hiệu ứng", c.sfx_volume, 10, 100, BLUE) {
            c.sfx_volume = v;
            dirty = true;
        }
        if dirty {
            state.sound.set_volumes(c.bgm_volume, c.sfx_volume);
            crate::rms::save_mod_prefs(c);
        }
        let (a, b, d, e, _) = self.assets.cache_counts();
        self.well(box_at(X, 492., W, 84.));
        self.icon(1706, X + 46., 534., 48.);
        self.label("Bộ nhớ đệm", X + 90., 519., 20., 355., BROWN, 0);
        self.label(
            &format!("Đang lưu {} hình ảnh", a + b + d + e),
            X + 90.,
            548.,
            17.,
            365.,
            0x8e5b32,
            0,
        );
        if self.button(box_at(RIGHT + 113., 508., 232., 53.), "Dọn RAM", GOLD, 21.) {
            let n = self.assets.evict_lru_textures();
            state.push_info_toast(format!("Đã giải phóng {n} hình ảnh cũ khỏi RAM"));
        }
    }
    fn appearance(&mut self, state: &mut GameState) {
        self.title(1, 32., "Kiểu menu");
        let c = &mut state.mod_config;
        self.button(box_at(X, 55., COL, 55.), "Menu mới", GREEN, 21.);
        if self.button(box_at(RIGHT, 55., COL, 55.), "Menu cổ điển", SAND, 21.) {
            c.classic_menu = true;
            crate::rms::save_mod_prefs(c);
            self.ui.panel_ui.suppress_outside_click();
            state.push_info_toast("Đã chuyển sang menu cổ điển".to_owned());
            return;
        }
        self.title(2, 139., "Hiển thị");
        let list = [
            (c.grid_inventory, "Túi dạng lưới", None, 12846),
            (c.mobile_mode, "Chế độ di động", None, 11493),
            (c.show_world_chat, "Chat thế giới", None, 11743),
            (c.show_farm_hud, "Thống kê khi farm", None, 930),
        ];
        if let Some(i) = self.rows(162., 137., list) {
            match i {
                0 => c.grid_inventory = !c.grid_inventory,
                1 => {
                    c.mobile_mode = !c.mobile_mode;
                    crate::rms::save_mobile_mode(c.mobile_mode);
                    state.mobile_touch.reset_controls();
                }
                2 => c.show_world_chat = !c.show_world_chat,
                _ => c.show_farm_hud = !c.show_farm_hud,
            }
            if i != 1 {
                crate::rms::save_mod_prefs(c);
            }
        }
        self.title(3, 328., "Thống kê phiên farm");
        let t = &state.farm_stats;
        let seconds = t.started_at.elapsed().as_secs().max(1);
        let stats = [
            (
                1021,
                "Thời gian",
                format!("{} phút {} giây", seconds / 60, seconds % 60),
                String::new(),
                BROWN,
            ),
            (
                8935,
                "Quái đã hạ",
                format_number_vi(t.mobs_killed.min(i64::MAX as u64) as i64),
                String::new(),
                0xab3022,
            ),
            (
                12182,
                "Sức mạnh / Tiềm năng",
                format!("+{}", format_compact_vi(t.power_gained)),
                format!("{}/giờ", format_compact_vi(t.power_per_hour())),
                0x1568ad,
            ),
            (
                930,
                "Vàng",
                format!("+{}", format_compact_vi(t.gold_gained)),
                format!("{}/giờ", format_compact_vi(t.gold_per_hour())),
                0xa25800,
            ),
        ];
        for (i, (id, title, value, rate, ink)) in stats.into_iter().enumerate() {
            let x = if i % 2 == 0 { X } else { RIGHT };
            let y = 351. + (i / 2) as f32 * 87.;
            self.well(box_at(x, y, COL, 77.));
            self.icon(id, x + 40., y + 38., 46.);
            self.label(title, x + 80., y + 22., 17., 265., 0x8d5529, 0);
            self.label(
                &value,
                x + 80.,
                y + 52.,
                23.,
                if rate.is_empty() { 257. } else { 144. },
                ink,
                0,
            );
            self.label(&rate, x + COL - 15., y + 52., 16., 116., 0x80502a, 1);
        }
        if self.button(
            box_at(X + W / 2. - 138., 528., 276., 48.),
            "Đặt lại thống kê",
            GOLD,
            19.,
        ) {
            state.farm_stats.reset();
            state.push_info_toast("Đã đặt lại thống kê phiên farm".to_owned());
        }
    }
}

impl Desk<'_> {
    fn items(&mut self, state: &mut GameState) {
        let can_filter = crate::auto_items::ACTIVATION_SET_DISCARD_ENABLED;
        if can_filter && self.ui.panel_ui.mod_discard_set_picker {
            let b = self.r(box_at(X, 18., W, 554.));
            draw_discard_set_picker(self.ui, state, b);
            return;
        }
        self.title(1, 32., "Tự vứt trang bị");
        let on = state.mod_config.auto_discard_non_skh;
        self.well(box_at(X, 55., W, if on { 120. } else { 66. }));
        let span = if can_filter { COL } else { W - 8. };
        if self.toggle(
            box_at(X + 4., 59., span, 58.),
            934,
            "Vứt đồ không kích hoạt",
            Some("vutdo"),
            on,
        ) {
            toggle_auto_discard_from_menu(state);
        }
        if can_filter
            && self.button(
                box_at(RIGHT, 64., COL - 12., 48.),
                &format!(
                    "Lọc set kích hoạt ({})",
                    state.mod_config.auto_discard_sets.len()
                ),
                GOLD,
                19.,
            )
        {
            self.ui.panel_ui.mod_discard_set_picker = true;
            return;
        }
        let y = if on {
            self.line(X + 15., 116., X + W - 15., 116., 1.3, 0xe6c896);
            let god = state.mod_config.auto_discard_god_items;
            if self.toggle(
                box_at(X + 4., 117., W - 8., 54.),
                1695,
                "Vứt cả đồ Thần Linh",
                None,
                god,
            ) {
                toggle_discard_god_from_menu(state);
            }
            let pickup = !state.mod_config.auto_discard_existing_bag;
            if self.button(
                box_at(X, 185., COL, 49.),
                "Chỉ đồ mới nhặt",
                if pickup { GREEN } else { SAND },
                19.,
            ) && !pickup
            {
                crate::auto_items::set_auto_discard_existing_bag(state, false);
                crate::rms::save_mod_prefs(&state.mod_config);
            }
            if self.button(
                box_at(RIGHT, 185., COL, 49.),
                "Cả đồ trong hành trang",
                if pickup { SAND } else { RED },
                19.,
            ) && pickup
            {
                state.pending_bag_discard = Some(crate::state::BagDiscardConfirmation::ChangeScope);
            }
            let kept = state
                .mod_config
                .discard_protected_bag
                .values()
                .sum::<usize>();
            let line = if pickup {
                format!("Đang giữ {kept} món có sẵn trong túi.")
            } else {
                "Bộ lọc áp dụng cả với trang bị đang có trong túi.".to_owned()
            };
            self.label(
                &line,
                X + W / 2.,
                254.,
                17.,
                W - 30.,
                if pickup { 0x36672c } else { 0xa32418 },
                2,
            );
            294.
        } else {
            self.icon(9406, X + 25., 156., 33.);
            self.label(
                "Bật bộ lọc để chọn loại trang bị và phạm vi áp dụng.",
                X + 55.,
                156.,
                18.,
                W - 65.,
                0x89522b,
                0,
            );
            205.
        };
        self.title(2, y, "Tự sử dụng & mở vật phẩm");
        let timed = state.mod_config.auto_timed_uses.len();
        let open = state.mod_config.auto_open_items.len();
        let top = y + 24.;
        if timed + open == 0 {
            let h = (576. - top - 14.) / 2.;
            for (i, (icon, t, line1, line2)) in [
                (
                    10716,
                    "Tự sử dụng",
                    "Chọn vật phẩm có thời hạn trong Hành trang,",
                    "sau đó chọn “Auto sử dụng”.",
                ),
                (
                    6983,
                    "Tự mở",
                    "Chọn hộp quà hoặc Capsule trong Hành trang,",
                    "sau đó chọn “Auto mở”.",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let y = top + i as f32 * (h + 14.);
                self.well(box_at(X, y, W, h));
                let mid = y + h / 2.;
                self.circle(X + 84., mid, 49., 0xf1cd8f);
                self.circle(X + 84., mid, 46., 0xffe6a8);
                self.icon(icon, X + 84., mid, 72.);
                self.label(t, X + 164., mid - 31., 22., W - 182., 0x893d0f, 0);
                self.label(line1, X + 164., mid + 2., 18., W - 182., BROWN, 0);
                self.label(line2, X + 164., mid + 28., 18., W - 182., BROWN, 0);
            }
            return;
        }
        let now = Instant::now();
        let items = state
            .mod_config
            .auto_timed_uses
            .iter()
            .map(|a| {
                let left = a.next_use_at.saturating_duration_since(now).as_secs();
                (
                    a.template_id,
                    true,
                    crate::auto_items::format_duration_short(left),
                )
            })
            .chain(state.mod_config.auto_open_items.iter().map(|a| {
                (
                    a.template_id,
                    false,
                    format!(
                        "x{}",
                        crate::auto_items::bag_item_total_qty(state, a.template_id)
                    ),
                )
            }))
            .collect::<Vec<_>>();
        let bounds = box_at(X, top, W, 514. - top);
        self.well(bounds);
        let area = self.r(inset(bounds, 4.));
        let ev = input(self.ui, false);
        let step = 58. * self.u;
        let _ = self
            .ui
            .panel_ui
            .list
            .update(area, items.len() as f32 * step, false, ev);
        let offset = self.ui.panel_ui.list.offset;
        clip(self.ui, Some(area));
        let mut remove = None;
        for (i, (id, timed, remaining)) in items.iter().enumerate() {
            let y = top + 4. + i as f32 * 58. - offset / self.u;
            if y > 514. || y + 58. < top {
                continue;
            }
            let name = crate::auto_items::item_display_name(state, *id);
            if let Some(template) = state.item_templates.get(id) {
                self.icon(template.icon_id, X + 36., y + 29., 40.);
            }
            self.label(&name, X + 78., y + 29., 19., 280., BROWN, 0);
            self.label(
                if *timed {
                    "Tự sử dụng"
                } else {
                    "Tự mở"
                },
                X + 390.,
                y + 29.,
                17.,
                142.,
                0x3c6a27,
                0,
            );
            self.label(remaining, X + 584., y + 29., 18., 108., 0x88552b, 2);
            let b = box_at(X + 642., y + 7., 80., 44.);
            if y >= top - 3. && y + 51. <= 514. {
                if self.button(b, "Tắt", RED, 18.) {
                    remove = Some((*id, *timed));
                }
            } else {
                self.button_face(b, RED, false);
                self.button_text(b, "Tắt", RED, 18.);
            }
        }
        clip(self.ui, None);
        scrollbar(self.ui, area, offset, items.len() as f32 * step, self.u);
        if let Some((id, timed)) = remove {
            if timed {
                state
                    .mod_config
                    .auto_timed_uses
                    .retain(|v| v.template_id != id);
            } else {
                state
                    .mod_config
                    .auto_open_items
                    .retain(|v| v.template_id != id);
            }
            state.push_info_toast(format!(
                "Đã tắt {}",
                crate::auto_items::item_display_name(state, id)
            ));
        }
        if self.button(
            box_at(X, 526., W, 50.),
            &format!("Tắt tự sử dụng ({timed}) và tự mở ({open})"),
            RED,
            19.,
        ) {
            state.mod_config.auto_timed_uses.clear();
            state.mod_config.auto_open_items.clear();
            state.push_info_toast("Đã tắt tự sử dụng và tự mở vật phẩm".to_owned());
        }
    }
}
