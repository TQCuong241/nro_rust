use crate::{
    gameplay::{
        interact_primary_target, select_nearest_target, select_skill_shortcut, update_gameplay,
        use_senzu_bean,
    },
    network::NetworkSession,
    protocol::{build_return_home, build_revive, build_use_bag_item},
    render::toggle_panel,
    state::{ActivePanel, GameState, ScreenMode},
};
use macroquad::prelude::*;

pub const SKILL_SHORTCUT_KEYS: [KeyCode; crate::state::SKILL_SHORTCUT_COUNT] = [
    KeyCode::Key1,
    KeyCode::Key2,
    KeyCode::Key3,
    KeyCode::Key4,
    KeyCode::Key5,
    KeyCode::Key6,
    KeyCode::Key7,
    KeyCode::Key8,
    KeyCode::Key9,
    KeyCode::Key0,
];
pub const SKILL_NUMPAD_KEYS: [KeyCode; crate::state::SKILL_SHORTCUT_COUNT] = [
    KeyCode::Kp1, KeyCode::Kp2, KeyCode::Kp3, KeyCode::Kp4, KeyCode::Kp5,
    KeyCode::Kp6, KeyCode::Kp7, KeyCode::Kp8, KeyCode::Kp9, KeyCode::Kp0,
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MovementInput {
    pub horizontal: f32,
    pub vertical: f32,
    pub jump: bool,
}

impl MovementInput {
    pub fn from_buttons(left: bool, right: bool, up: bool, down: bool, jump: bool) -> Self {
        Self {
            horizontal: if left {
                -1.0
            } else if right {
                1.0
            } else {
                0.0
            },
            vertical: if up {
                -1.0
            } else if down {
                1.0
            } else {
                0.0
            },
            jump,
        }
    }
}

pub fn step_movement(
    state: &mut GameState,
    net: &mut NetworkSession,
    movement: MovementInput,
    dt: f32,
) {
    let movement = if state.chat_input_open
        || state.modal_notice.is_some()
        || state.typed_input.is_some()
        || state.active_panel != ActivePanel::None
    {
        state.player.motion.clear_pending_inputs();
        MovementInput::default()
    } else {
        movement
    };
    update_gameplay(
        state,
        net,
        movement.horizontal,
        movement.vertical,
        movement.jump,
        dt,
    );
}

pub fn handle_game_input(state: &mut GameState, net: &mut NetworkSession, dt: f32) {
    if state.screen != ScreenMode::Game {
        return;
    }
    if state.map.is_loading {
        state.player.motion.clear_pending_inputs();
        return;
    }
    crate::trade::poll_invite(state);
    if state.transport.time_transport.is_some() {
        if is_key_pressed(KeyCode::Space)
            || is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::KpEnter)
        {
            crate::transport::speed_up_time_transport(state, net);
        }
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if state.chat_input_open
        || state.modal_notice.is_some()
        || state.typed_input.is_some()
        || state.consignment_draft.is_some()
    {
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if state.active_panel == ActivePanel::NpcMenu
        && state
            .npc_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.remaining_speech_pages.is_some())
    {
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if is_key_pressed(KeyCode::Escape) {
        if state.active_panel == ActivePanel::Combine && state.combine.forge.mode.is_some()
            && !matches!(state.combine.forge.phase, crate::crystal_forge::Phase::Ready)
        {
            crate::crystal_forge::stop(state);
        } else if state.active_panel == ActivePanel::NpcMenu || state.intrinsic_dialog_open() {
            state.dismiss_npc_dialog();
        } else if state.clan.pending_kick_member.is_some() {
            state.clan.pending_kick_member = None;
        } else if state.pending_bag_discard.is_some() {
            state.pending_bag_discard = None;
        } else if state.pending_item_confirmation.is_some() {
            state.pending_item_confirmation = None;
        } else if state.pending_sale.is_some() {
            state.pending_sale = None;
        } else if state.item_dialog_open {
            state.item_dialog_open = false;
        } else if state.active_panel == ActivePanel::Trade {
            state.trade.back_requested = true;
        } else if crate::trade::visible_invite(state).is_some() {
            crate::trade::cancel(state, net);
        } else if state.player.dead && state.dead_menu_open {
            state.dead_menu_open = false;
        } else if state.active_panel != ActivePanel::None {
            state.active_panel = ActivePanel::None;
        } else {
            state.active_panel = ActivePanel::MainMenu;
        }
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if state.pending_item_confirmation.is_some()
        || state.pending_sale.is_some()
        || state.clan.pending_kick_member.is_some()
        || state.pending_bag_discard.is_some()
        || state.intrinsic_dialog_open()
        || state.active_panel == ActivePanel::BossRadar
    {
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if is_key_pressed(KeyCode::F1) {
        toggle_panel(state, net, ActivePanel::Inventory);
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if is_key_pressed(KeyCode::F2) {
        toggle_panel(state, net, ActivePanel::Skills);
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if is_key_pressed(KeyCode::F3) {
        toggle_panel(state, net, ActivePanel::Quests);
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if is_key_pressed(KeyCode::F4) {
        toggle_panel(state, net, ActivePanel::Clan);
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if is_key_pressed(KeyCode::F5) {
        toggle_panel(state, net, ActivePanel::MainMenu);
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if is_key_pressed(KeyCode::F6) && !crate::display::decrease_ui_scale_pressed() {
        toggle_panel(state, net, ActivePanel::ModSettings);
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if state.active_panel != ActivePanel::None {
        // Allow pressing the same single-letter shortcut again to toggle-close non-text panels.
        if !state.item_dialog_open {
            let toggle_close = match state.active_panel {
                ActivePanel::Inventory => is_key_pressed(KeyCode::I),
                ActivePanel::Equipment => is_key_pressed(KeyCode::E),
                ActivePanel::Quests => is_key_pressed(KeyCode::Q),
                ActivePanel::ZoneList => is_key_pressed(KeyCode::Z) || is_key_pressed(KeyCode::F),
                ActivePanel::Xmap => is_key_pressed(KeyCode::X),
                ActivePanel::ModSettings => is_key_pressed(KeyCode::M),
                ActivePanel::PacketLog => is_key_pressed(KeyCode::P),
                _ => false,
            };
            if toggle_close {
                state.active_panel = ActivePanel::None;
            }
        }
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if is_key_pressed(KeyCode::Slash) {
        state.open_chat(crate::state::ChatChannel::Zone);
        while get_char_pressed().is_some() {}
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    if is_key_pressed(KeyCode::I) {
        toggle_panel(state, net, ActivePanel::Inventory);
    }
    if is_key_pressed(KeyCode::E) {
        toggle_panel(state, net, ActivePanel::Equipment);
    }
    if is_key_pressed(KeyCode::Q) {
        toggle_panel(state, net, ActivePanel::Quests);
    }
    if is_key_pressed(KeyCode::Z) || is_key_pressed(KeyCode::F) {
        toggle_panel(state, net, ActivePanel::ZoneList);
    }
    if is_key_pressed(KeyCode::X) {
        if state.mod_config.xmap_target.is_some() {
            crate::xmap::finish_xmap(state, Some("Đã hủy Xmap".to_owned()));
        } else {
            toggle_panel(state, net, ActivePanel::Xmap);
        }
    }
    if is_key_pressed(KeyCode::M) {
        toggle_panel(state, net, ActivePanel::ModSettings);
    }
    if is_key_pressed(KeyCode::P) {
        toggle_panel(state, net, ActivePanel::PacketLog);
    }
    if state.active_panel != ActivePanel::None {
        step_movement(state, net, MovementInput::default(), dt);
        return;
    }
    // C# GameScr.cs:3178-3284 PC & Mod hotkeys
    if is_key_pressed(KeyCode::R) {
        if state.player.dead {
            net.send(build_revive());
        } else {
            state.open_chat(crate::state::ChatChannel::Zone);
            while get_char_pressed().is_some() {}
            step_movement(state, net, MovementInput::default(), dt);
            return;
        }
    }
    if !state.player.dead {
        if is_key_pressed(KeyCode::G) {
            if let Some(player_id) = state.target.player_id {
                crate::trade::invite(state, net, player_id);
            } else {
                state.push_info_toast("Vui lòng chọn mục tiêu!".to_owned());
            }
        }
        if is_key_pressed(KeyCode::C) {
            // C# `c`: use Capsule (194 = Capsule kỳ bí, 193 = Capsule thường)
            if !use_first_bag_item(state, net, &[194, 193]) {
                state.push_info_toast("Không có Capsule trong hành trang".to_owned());
            }
        }
        if is_key_pressed(KeyCode::B) {
            use_porata(state, net);
        }
        if is_key_pressed(KeyCode::Space) {
            let _ = use_senzu_bean(state, net);
        }
        if is_key_pressed(KeyCode::J) {
            crate::xmap::load_map(state, net, 0);
        }
        if is_key_pressed(KeyCode::K) {
            crate::xmap::load_map(state, net, 1);
        }
        if is_key_pressed(KeyCode::L) {
            crate::xmap::load_map(state, net, 2);
        }
    } else if is_key_pressed(KeyCode::H) {
        net.send(build_return_home());
    }
    if is_key_pressed(KeyCode::A) || is_key_pressed(KeyCode::U) {
        state.mod_config.auto_ak = !state.mod_config.auto_ak;
        state.push_info_toast(format!(
            "Tự động đánh: {}",
            if state.mod_config.auto_ak {
                "[Bật]"
            } else {
                "[Tắt]"
            }
        ));
    }
    if is_key_pressed(KeyCode::T) {
        state.mod_config.auto_attack = !state.mod_config.auto_attack;
        state.push_info_toast(format!(
            "Tàn sát quái: {}",
            if state.mod_config.auto_attack {
                "[Bật]"
            } else {
                "[Tắt]"
            }
        ));
    }
    if is_key_pressed(KeyCode::N) {
        state.mod_config.auto_pick = !state.mod_config.auto_pick;
        state.push_info_toast(format!(
            "Auto nhặt: {}",
            if state.mod_config.auto_pick {
                "[Bật]"
            } else {
                "[Tắt]"
            }
        ));
    }
    if is_key_pressed(KeyCode::Y) {
        toggle_panel(state, net, ActivePanel::WorldChat);
    }
    if is_key_pressed(KeyCode::Tab) {
        select_nearest_target(state);
    }
    if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
        if state.player.dead {
            state.dead_menu_open = !state.dead_menu_open;
        } else {
            interact_primary_target(state, net);
        }
    }

    if !state.player.dead {
        for (index, (key, numpad)) in SKILL_SHORTCUT_KEYS.into_iter().zip(SKILL_NUMPAD_KEYS).enumerate() {
            if is_key_pressed(key) || is_key_pressed(numpad) {
                select_skill_shortcut(state, net, index);
            }
        }
    }

    let key_movement = MovementInput::from_buttons(
        is_key_down(KeyCode::Left),
        is_key_down(KeyCode::Right),
        is_key_down(KeyCode::Up),
        is_key_down(KeyCode::Down),
        is_key_pressed(KeyCode::Up),
    );
    let movement = if state.mod_config.mobile_mode && state.mobile_touch.analog_active {
        state.mobile_touch.movement
    } else {
        key_movement
    };
    step_movement(state, net, movement, dt);
}

const PORATA_TEMPLATES: [i16; 2] = [921, 454];

pub(crate) fn can_use_porata(state: &GameState) -> bool {
    state.screen == ScreenMode::Game
        && !state.map.is_loading
        && state.transport.time_transport.is_none()
        && !state.player.dead
        && state.active_panel == ActivePanel::None
        && !state.chat_input_open
        && state.modal_notice.is_none()
        && state.typed_input.is_none()
        && state.consignment_draft.is_none()
        && state.pending_item_confirmation.is_none()
        && !state.intrinsic_dialog_open()
}

pub(crate) fn use_porata(state: &mut GameState, net: &mut NetworkSession) {
    if can_use_porata(state) && !use_first_bag_item(state, net, &PORATA_TEMPLATES) {
        state.push_info_toast("Không có Bông tai Porata trong hành trang".to_owned());
    }
}

pub(crate) fn porata_icon_id(state: &GameState) -> i16 {
    let template_id = first_bag_item(state, &PORATA_TEMPLATES).map_or(454, |(_, id)| id);
    let legacy_icon = if template_id == 921 { 7993 } else { 3896 };
    state
        .item_templates
        .get(&template_id)
        .map_or(legacy_icon, |item| item.icon_id)
}

pub(crate) fn has_porata(state: &GameState) -> bool {
    first_bag_item(state, &PORATA_TEMPLATES).is_some()
}

fn first_bag_item(state: &GameState, template_ids: &[i16]) -> Option<(i8, i16)> {
    template_ids.iter().find_map(|&template_id| {
        let slot = state.player.inventory.iter().position(|slot| {
            slot.as_ref()
                .is_some_and(|item| item.template_id == template_id && item.quantity > 0)
        })?;
        Some((i8::try_from(slot).ok()?, template_id))
    })
}

fn use_first_bag_item(
    state: &GameState,
    net: &mut NetworkSession,
    template_ids: &[i16],
) -> bool {
    first_bag_item(state, template_ids)
        .is_some_and(|(slot, _)| net.send(build_use_bag_item(slot)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::T_TOP;

    #[test]
    fn porata_uses_the_icon_and_slot_of_the_highest_available_level() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let earring = |slot, template_id, quantity| crate::state::ItemEntry {
            slot,
            template_id,
            quantity,
            info: String::new(),
            content: String::new(),
            options: Vec::new(),
        };
        state.player.inventory = vec![Some(earring(0, 454, 1)), None, Some(earring(2, 921, 1))];
        assert_eq!(first_bag_item(&state, &PORATA_TEMPLATES), Some((2, 921)));
        assert_eq!(porata_icon_id(&state), 7993);

        state.player.inventory[2] = Some(earring(2, 921, 0));
        assert_eq!(first_bag_item(&state, &PORATA_TEMPLATES), Some((0, 454)));
        assert_eq!(porata_icon_id(&state), 3896);
    }

    #[test]
    fn all_ten_shortcuts_share_the_number_row_mapping() {
        assert_eq!(
            SKILL_SHORTCUT_KEYS.len(),
            crate::state::SKILL_SHORTCUT_COUNT
        );
        assert_eq!(SKILL_SHORTCUT_KEYS[8], KeyCode::Key9);
        assert_eq!(SKILL_SHORTCUT_KEYS[9], KeyCode::Key0);
    }

    #[test]
    fn pc_arrows_prioritize_left_and_up_like_game_scr() {
        let movement = MovementInput::from_buttons(true, true, true, true, false);
        assert_eq!(movement.horizontal, -1.0);
        assert_eq!(movement.vertical, -1.0);
    }

    #[test]
    fn dialogs_and_chat_capture_controls_but_keep_character_updates_running() {
        for mode in 0..3 {
            let mut state = GameState::new("offline".to_owned(), 14445);
            state.screen = ScreenMode::Game;
            state.map.tmw = 20;
            state.map.tmh = 10;
            state.map.types = vec![0; 200];
            for column in 0..20 {
                state.map.types[5 * 20 + column] = T_TOP;
            }
            state.player.x = 160;
            state.player.y = 120;
            match mode {
                0 => state.active_panel = ActivePanel::Inventory,
                1 => state.chat_input_open = true,
                _ => state.modal_notice = Some("notice".to_owned()),
            }
            step_movement(
                &mut state,
                &mut NetworkSession::new(),
                MovementInput::from_buttons(false, true, false, false, false),
                0.02,
            );
            assert_eq!(state.player.x, 160);
            assert_eq!(state.player.motion.ticks, 2);
        }
    }

    #[test]
    fn opening_chat_discards_a_jump_buffered_between_logic_ticks() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.map.tmw = 20;
        state.map.tmh = 10;
        state.map.types = vec![0; 200];
        state.map.types[5 * 20 + 6] = T_TOP;
        state.player.x = 160;
        state.player.y = 120;
        let mut net = NetworkSession::new();
        step_movement(
            &mut state,
            &mut net,
            MovementInput {
                jump: true,
                ..Default::default()
            },
            0.001,
        );
        assert_eq!(state.player.motion.ticks, 0);
        state.chat_input_open = true;
        step_movement(&mut state, &mut net, MovementInput::default(), 0.009);
        assert_eq!(state.player.motion.ticks, 1);
        assert_eq!(
            state.player.motion.phase,
            crate::movement::MotionPhase::Standing
        );
    }
}
