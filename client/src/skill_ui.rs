use super::*;
use crate::state::{LearnedSkill, SkillLevelInfo, SkillTemplate};

const ROW_HEIGHT: f32 = 60.0;
const ROW_TITLE_SIZE: f32 = 18.0;
const BLUE_INK: u32 = 33023;
const BOLD_BLUE: u32 = 6520319;
const GREEN_TEXT: u32 = 21285;
const GREEN_DETAIL: u32 = 8701737;
const BOLD_GREEN: u32 = 52224;

struct SkillRowLayout {
    bounds: Rect,
    label: Rect,
    frame: Rect,
    icon: Rect,
}

impl SkillRowLayout {
    fn new(area: Rect, index: usize, offset: f32) -> Self {
        let bounds = Rect::new(
            area.x,
            area.y + index as f32 * ROW_HEIGHT - offset,
            area.w,
            ROW_HEIGHT - 2.0,
        );
        Self {
            bounds,
            label: Rect::new(bounds.x + 60.0, bounds.y, bounds.w - 60.0, 56.0),
            frame: Rect::new(bounds.x, bounds.y, 56.0, 56.0),
            icon: Rect::new(bounds.x + 8.0, bounds.y + 8.0, 40.0, 40.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SkillSelection {
    Stat(u8),
    ConfirmStat(u8),
    Template(i16),
    Shortcut(i16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SkillAction {
    LearnInfo,
    UpgradeInfo,
    Assign,
    Slot(usize),
    Increase(i16),
    ToggleAuto,
    Close,
}

pub(super) fn templates(state: &GameState) -> Vec<SkillTemplate> {
    let mut result: Vec<_> = state
        .skill_templates
        .values()
        .filter(|template| i16::from(template.class_id) == i16::from(state.player.class_id))
        .cloned()
        .collect();
    result.sort_by_key(|template| (template.order, template.id));
    for skill in &state.player.skills {
        if !result
            .iter()
            .any(|template| template.id == skill.template_id)
        {
            result.push(SkillTemplate {
                id: skill.template_id,
                name: skill.name.clone(),
                icon_id: skill.icon_id,
                max_point: skill.point as i8,
                levels: vec![SkillLevelInfo {
                    skill_id: skill.skill_id,
                    point: skill.point,
                    mana_use: skill.mana_use,
                    cooldown_ms: skill.cooldown_ms.min(i32::MAX as u64) as i32,
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
    }
    result
}

pub(super) fn learned<'a>(state: &'a GameState, template: &SkillTemplate) -> Option<&'a LearnedSkill> {
    state
        .player
        .skills
        .iter()
        .find(|skill| skill.template_id == template.id)
}

pub(super) fn next_level<'a>(
    template: &'a SkillTemplate,
    skill: Option<&LearnedSkill>,
) -> Option<&'a SkillLevelInfo> {
    let point = skill.map_or(0, |skill| skill.point);
    template
        .levels
        .iter()
        .filter(|level| level.point > point)
        .min_by_key(|level| level.point)
}

pub(super) fn amount(value: i64) -> String {
    if value.unsigned_abs() < 10_000 {
        value.to_string()
    } else {
        native_money(value).replace('m', "Tr").replace('b', "Tỉ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click_fixture() -> (UiController, GameState) {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.active_panel = ActivePanel::Skills;
        state.player.hp_base = 100;
        state.player.potential = 1_000_000;
        state.player.potential_gains = [20, 20, 1];
        for id in [2, 9] {
            state
                .skill_templates
                .insert((0, id), template(id, id as usize, 0));
            state.player.skills.push(LearnedSkill {
                template_id: id,
                skill_id: id * 10,
                point: 1,
                ..Default::default()
            });
        }
        let mut ui = UiController::new(None);
        ui.panel_ui.enter(ActivePanel::Skills);
        (ui, state)
    }

    #[test]
    fn clicking_a_skill_opens_its_native_actions_without_using_it() {
        let (mut ui, mut state) = click_fixture();
        let (mut net, sent) = NetworkSession::recording();
        activate_skill_row(&mut ui, &mut state, &mut net, 7, 420.0);
        assert_eq!(ui.panel_ui.skill, Some(SkillSelection::Template(9)));
        assert_eq!(ui.panel_ui.skill_row, Some(7));
        assert_eq!(ui.panel_ui.context_menu.anchor_y, 420.0);
        assert!(state.item_dialog_open);
        assert_eq!(state.player.selected_skill, 0);
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn skill_actions_match_unlearned_learned_and_max_level_native_menus() {
        let (_, mut state) = click_fixture();
        let template = template(2, 0, 0);
        let actions = |state: &GameState| {
            skill_actions(state, SkillSelection::Template(2), Some(&template))
                .into_iter()
                .map(|(_, action)| action)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            actions(&state),
            vec![SkillAction::UpgradeInfo, SkillAction::Assign]
        );
        state.player.skills[0].point = 7;
        assert_eq!(
            actions(&state),
            vec![SkillAction::Assign, SkillAction::Close]
        );
        state.player.skills.clear();
        assert_eq!(actions(&state), vec![SkillAction::LearnInfo]);
    }

    #[test]
    fn unaffordable_stat_clicks_show_a_notice_without_opening_a_spend_menu() {
        let (mut ui, mut state) = click_fixture();
        state.player.potential = 1099;
        let (mut net, sent) = NetworkSession::recording();
        activate_skill_row(&mut ui, &mut state, &mut net, 0, 220.0);
        assert!(ui.panel_ui.skill.is_none());
        assert!(!state.item_dialog_open);
        assert!(state.modal_notice.as_deref().unwrap().contains("1.100"));
        assert_eq!(ui.panel_ui.skill_row, Some(0));
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn native_low_potential_and_critical_clicks_require_confirmation() {
        let (mut ui, mut state) = click_fixture();
        let (mut net, sent) = NetworkSession::recording();
        for index in [0, 1, 2, 4] {
            state.player.potential = stat_cost(&state, index, 1);
            activate_skill_row(&mut ui, &mut state, &mut net, usize::from(index), 220.0);
            assert_eq!(ui.panel_ui.skill, Some(SkillSelection::ConfirmStat(index)));
            assert!(state.item_dialog_open);
            assert!(sent.try_recv().is_err());
            perform_skill_action(
                &mut ui,
                &mut state,
                &mut net,
                SkillSelection::ConfirmStat(index),
                SkillAction::Close,
            );
            assert_eq!(state.player.potential, stat_cost(&state, index, 1));
            assert!(!state.item_dialog_open);
            assert!(sent.try_recv().is_err());
        }
    }

    #[test]
    fn every_base_stat_can_start_and_stop_auto_from_its_action_menu() {
        for stat in 0u8..5 {
            let (mut ui, mut state) = click_fixture();
            let (mut net, sent) = NetworkSession::recording();
            state.player.damage_base = 10;
            state.player.potential = 100_000_000;
            for enabled in [true, false] {
                if !enabled {
                    // The user must still be able to stop after the last purchase.
                    state.player.potential = 0;
                }
                activate_skill_row(&mut ui, &mut state, &mut net, usize::from(stat), 220.0);
                let selection = ui.panel_ui.skill.expect("stat menu");
                let (caption, action) = skill_actions(&state, selection, None)
                    .into_iter()
                    .find(|(_, action)| *action == SkillAction::ToggleAuto)
                    .expect("auto control");
                assert_eq!(caption.replace('\n', " "), if enabled { "Tự cộng" } else { "Tắt tự cộng" });
                perform_skill_action(&mut ui, &mut state, &mut net, selection, action);
                assert_eq!(state.auto_stat.map(|auto| auto.index), enabled.then_some(stat));
                assert!(!state.item_dialog_open);
                assert!(sent.try_recv().is_err());
            }
        }
    }

    #[test]
    fn native_stat_menus_offer_affordable_batches_and_all_armor_batches() {
        let (mut ui, mut state) = click_fixture();
        let (mut net, sent) = NetworkSession::recording();
        state.player.potential = stat_cost(&state, 0, 10);
        activate_skill_row(&mut ui, &mut state, &mut net, 0, 220.0);
        assert_eq!(ui.panel_ui.skill, Some(SkillSelection::Stat(0)));
        let counts = |index| {
            skill_actions(&state, SkillSelection::Stat(index), None)
                .into_iter()
                .map(|(_, action)| action)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            counts(0),
            vec![
                SkillAction::Increase(1),
                SkillAction::Increase(10),
                SkillAction::ToggleAuto
            ]
        );
        assert_eq!(
            counts(3),
            vec![
                SkillAction::Increase(1),
                SkillAction::Increase(10),
                SkillAction::Increase(100),
                SkillAction::ToggleAuto,
            ]
        );
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn confirmed_stat_increases_send_the_native_packet_without_spending_locally() {
        let (mut ui, mut state) = click_fixture();
        let (mut net, sent) = NetworkSession::recording();
        state.player.potential = 1100;
        activate_skill_row(&mut ui, &mut state, &mut net, 0, 220.0);
        perform_skill_action(
            &mut ui,
            &mut state,
            &mut net,
            SkillSelection::ConfirmStat(0),
            SkillAction::Increase(1),
        );
        assert_eq!(sent.try_recv().unwrap(), build_increase_point(0, 1));
        assert!(sent.try_recv().is_err());
        assert_eq!(state.player.potential, 1100);
        assert_eq!(state.player.hp_base, 100);
        assert!(!state.item_dialog_open);
        assert!(ui.panel_ui.skill.is_none());
        assert_eq!(state.active_panel, ActivePanel::Skills);
    }

    #[test]
    fn changed_potential_is_rechecked_before_sending_a_stat_increase() {
        let (mut ui, mut state) = click_fixture();
        let (mut net, sent) = NetworkSession::recording();
        activate_skill_row(&mut ui, &mut state, &mut net, 0, 220.0);
        state.player.potential = 0;
        perform_skill_action(
            &mut ui,
            &mut state,
            &mut net,
            SkillSelection::Stat(0),
            SkillAction::Increase(100),
        );
        assert!(sent.try_recv().is_err());
        assert_eq!(state.player.hp_base, 100);
        assert!(state.modal_notice.is_some());
        assert!(!state.item_dialog_open);
    }

    #[test]
    fn learning_and_upgrade_guidance_close_the_previous_menu_without_learning_locally() {
        for action in [SkillAction::LearnInfo, SkillAction::UpgradeInfo] {
            let (mut ui, mut state) = click_fixture();
            if action == SkillAction::LearnInfo {
                state.player.skills.clear();
            }
            let learned_count = state.player.skills.len();
            let (mut net, sent) = NetworkSession::recording();
            activate_skill_row(&mut ui, &mut state, &mut net, 6, 420.0);
            perform_skill_action(
                &mut ui,
                &mut state,
                &mut net,
                SkillSelection::Template(2),
                action,
            );
            assert!(state.modal_notice.as_deref().unwrap().contains("Urôn"));
            assert!(ui.panel_ui.skill.is_none());
            assert!(!state.item_dialog_open);
            assert_eq!(ui.panel_ui.skill_row, Some(6));
            assert_eq!(state.active_panel, ActivePanel::Skills);
            assert_eq!(state.player.skills.len(), learned_count);
            assert_eq!(state.player.potential, 1_000_000);
            assert!(sent.try_recv().is_err());
        }
    }

    #[test]
    fn special_skill_guidance_uses_whis_without_an_invented_learning_packet() {
        let (mut ui, mut state) = click_fixture();
        state.skill_templates.get_mut(&(0, 2)).unwrap().skill_type = 4;
        let (mut net, sent) = NetworkSession::recording();
        for action in [SkillAction::UpgradeInfo, SkillAction::LearnInfo] {
            if action == SkillAction::LearnInfo {
                state.player.skills.clear();
            }
            activate_skill_row(&mut ui, &mut state, &mut net, 6, 420.0);
            perform_skill_action(
                &mut ui,
                &mut state,
                &mut net,
                SkillSelection::Template(2),
                action,
            );
            assert!(state.modal_notice.as_deref().unwrap().contains("Whis"));
            assert!(!state.item_dialog_open);
            assert!(sent.try_recv().is_err());
        }
    }

    #[test]
    fn all_ten_assignment_clicks_move_the_old_slot_and_send_server_persistence() {
        for slot in 0..crate::state::SKILL_SHORTCUT_COUNT {
            let (mut ui, mut state) = click_fixture();
            let (mut net, sent) = NetworkSession::recording();
            activate_skill_row(&mut ui, &mut state, &mut net, 7, 420.0);
            perform_skill_action(
                &mut ui,
                &mut state,
                &mut net,
                SkillSelection::Template(9),
                SkillAction::Assign,
            );
            assert_eq!(ui.panel_ui.skill, Some(SkillSelection::Shortcut(9)));
            assert!(sent.try_recv().is_err());
            perform_skill_action(
                &mut ui,
                &mut state,
                &mut net,
                SkillSelection::Shortcut(9),
                SkillAction::Slot(slot),
            );
            let packet = sent.try_recv().unwrap();
            assert_eq!(packet.command, -113);
            let mut expected = [-1i8; crate::state::SKILL_SHORTCUT_COUNT];
            expected[0] = 2;
            expected[slot] = 9;
            assert_eq!(packet.payload, expected.map(|value| value as u8).to_vec());
            assert_eq!(state.player.skill_shortcut(slot), Some(1));
            assert_eq!(
                state
                    .player
                    .skill_shortcut_templates()
                    .iter()
                    .filter(|value| **value == Some(9))
                    .count(),
                1
            );
            assert_eq!(state.player.selected_skill, 0);
            assert!(!state.item_dialog_open);
            assert_eq!(state.active_panel, ActivePanel::Skills);
            assert!(sent.try_recv().is_err());
        }
    }

    #[test]
    fn disconnected_assignment_rolls_back_instead_of_pretending_to_save() {
        let (mut ui, mut state) = click_fixture();
        let mut net = NetworkSession::new();
        activate_skill_row(&mut ui, &mut state, &mut net, 7, 420.0);
        perform_skill_action(
            &mut ui,
            &mut state,
            &mut net,
            SkillSelection::Shortcut(9),
            SkillAction::Slot(8),
        );
        assert!(state.player.skill_shortcuts.is_none());
        assert_eq!(state.player.skill_shortcut(1), Some(1));
        assert!(state.modal_notice.is_some());
        assert!(!state.item_dialog_open);
    }

    #[test]
    fn dead_characters_cannot_activate_stat_skill_or_intrinsic_rows() {
        let (mut ui, mut state) = click_fixture();
        state.player.dead = true;
        let (mut net, sent) = NetworkSession::recording();
        for row in [0, 5, 6] {
            activate_skill_row(&mut ui, &mut state, &mut net, row, 420.0);
            assert!(!state.item_dialog_open);
            assert!(ui.panel_ui.skill.is_none());
            assert!(state.modal_notice.is_some());
            assert!(sent.try_recv().is_err());
        }
    }

    #[test]
    fn skill_icon_frames_are_square_and_do_not_cover_the_label_column() {
        let area = Rect::new(4.0, 160.0, 342.0, 408.0);
        for index in 0..18 {
            let row = SkillRowLayout::new(area, index, 256.0);
            assert_eq!(row.frame.w, 56.0);
            assert_eq!(row.frame.h, 56.0);
            assert_eq!(row.frame.center(), row.icon.center());
            assert_eq!(row.frame.right() + 4.0, row.label.x);
            assert!(row.icon.x >= row.frame.x);
            assert!(row.icon.y >= row.frame.y);
            assert!(row.icon.right() <= row.frame.right());
            assert!(row.icon.bottom() <= row.frame.bottom());
        }
    }

    #[test]
    fn scrolling_keeps_skill_frames_icons_and_labels_aligned() {
        let area = Rect::new(4.0, 160.0, 342.0, 408.0);
        for offset in [0.0, 0.5, 59.75, 256.0, 780.0] {
            let row = SkillRowLayout::new(area, 6, offset);
            assert_eq!(row.bounds.y, 520.0 - offset);
            assert_eq!(row.frame.y, row.bounds.y);
            assert_eq!(row.label.y, row.bounds.y);
            assert_eq!(row.icon.y, row.bounds.y + 8.0);
            assert_eq!(row.bounds.h, ROW_HEIGHT - 2.0);
        }
    }

    #[test]
    fn native_skill_requirements_use_k_tr_and_billion_suffixes() {
        for (value, expected) in [
            (1000, "1000"),
            (9999, "9999"),
            (10000, "10k"),
            (22000, "22k"),
            (150_000_000, "150Tr"),
            (1_200_000_000, "1,2Tỉ"),
        ] {
            assert_eq!(amount(value), expected);
        }
    }

    #[test]
    fn clicking_intrinsic_requests_the_server_menu_without_changing_local_stats() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.active_panel = ActivePanel::Skills;
        state.player.potential = 12345;
        let (mut net, sent) = NetworkSession::recording();
        open_intrinsic(&mut state, &mut net);
        let packet = sent.try_recv().unwrap();
        assert_eq!(packet.command, 112);
        assert_eq!(packet.payload, vec![0]);
        assert_eq!(state.active_panel, ActivePanel::Skills);
        assert_eq!(state.player.potential, 12345);
        let mut offline = NetworkSession::new();
        open_intrinsic(&mut state, &mut offline);
        assert!(state.modal_notice.is_some());
    }

    fn template(id: i16, order: usize, class_id: u8) -> SkillTemplate {
        SkillTemplate {
            id,
            order,
            class_id,
            name: format!("Kỹ năng {id}"),
            max_point: 7,
            damage_info: "Sát thương: #".to_owned(),
            description: "Mô tả từ máy chủ".to_owned(),
            levels: vec![
                SkillLevelInfo {
                    skill_id: id * 10,
                    point: 1,
                    power_required: 1000,
                    mana_use: 15,
                    cooldown_ms: 1500,
                    damage: 100,
                    ..Default::default()
                },
                SkillLevelInfo {
                    skill_id: id * 10 + 1,
                    point: 2,
                    power_required: 1000000,
                    damage: 110,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn skill_rows_include_unlearned_skills_in_server_order_for_the_current_class() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        for template in [template(9, 0, 0), template(2, 1, 0), template(3, 0, 1)] {
            state
                .skill_templates
                .insert((template.class_id, template.id), template);
        }
        state.player.skills.push(LearnedSkill {
            template_id: 9,
            point: 1,
            ..Default::default()
        });
        let rows = templates(&state);
        assert_eq!(
            rows.iter().map(|template| template.id).collect::<Vec<_>>(),
            [9, 2]
        );
        assert_eq!(
            skill_summary(&rows[0], learned(&state, &rows[0])),
            "Cấp 2 cần 1Tr tiềm năng"
        );
        assert_eq!(
            skill_summary(&rows[1], None),
            "Đủ 1000 tiềm năng đến Sư phụ để học"
        );
    }

    #[test]
    fn skill_details_show_description_current_level_and_next_level_requirements() {
        let template = template(2, 0, 0);
        let skill = LearnedSkill {
            template_id: 2,
            skill_id: 20,
            point: 1,
            ..Default::default()
        };
        let details = skill_details(&template, Some(&skill));
        for expected in [
            "Mô tả từ máy chủ",
            "Cấp độ: 1",
            "Sát thương: 100",
            "KI tiêu hao: 15",
            "Hồi chiêu: 1.5s",
            "Cấp kế cần 1Tr tiềm năng",
            "Sát thương: 110",
        ] {
            assert!(
                details.iter().any(|(line, _, _)| line == expected),
                "missing {expected}"
            );
        }
        let details = skill_details(&template, None);
        assert!(details.iter().any(|(line, _, _)| line == "Chưa học"));
        assert!(
            details
                .iter()
                .any(|(line, _, _)| line == "Để học cần 1000 tiềm năng")
        );
        assert_eq!(proficiency(425), "42.5%");
        assert_eq!(proficiency(420), "42%");
        assert_eq!(proficiency(1000), "MAX");
        assert_eq!(cooldown(0), "0");
        assert_eq!(cooldown(1050), "1.05");
    }

    #[test]
    fn max_level_and_special_skill_rows_do_not_offer_next_level_potential_requirements() {
        let mut template = template(2, 0, 0);
        let mut skill = LearnedSkill {
            template_id: 2,
            point: 7,
            ..Default::default()
        };
        assert_eq!(skill_summary(&template, Some(&skill)), "Đã đạt cấp tối đa");
        template.skill_type = 4;
        skill.point = 1;
        skill.cur_exp = 425;
        assert_eq!(
            skill_summary(&template, Some(&skill)),
            "Thành thạo: (42.5%)"
        );
        assert!(
            !skill_details(&template, Some(&skill))
                .iter()
                .any(|(line, _, _)| line.starts_with("Cấp kế cần"))
        );
    }

    #[test]
    fn stat_rows_use_server_base_stats_gains_and_native_costs_without_overflow() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.hp_base = 100;
        state.player.mp_base = 200;
        state.player.damage_base = 10;
        state.player.def_base = 2;
        state.player.crit_base = 3;
        state.player.damage_point_cost = 100;
        state.player.potential_gains = [20, 20, 1];
        assert_eq!(stat_title(&state, 0), "HP gốc: 100");
        assert_eq!(stat_title(&state, 4), "Chí mạng gốc: 3%");
        assert_eq!(stat_gain(&state, 0), 20);
        assert_eq!(stat_cost(&state, 0, 10), 11900);
        assert_eq!(stat_cost(&state, 1, 1), 1200);
        assert_eq!(stat_cost(&state, 2, 10), 14500);
        assert_eq!(stat_cost(&state, 3, 10), 11500000);
        assert_eq!(stat_cost(&state, 4, 1), 5000000000);
        state.player.hp_base = i64::MAX;
        state.player.def_base = i64::MAX;
        assert_eq!(stat_cost(&state, 0, 100), i64::MAX);
        assert_eq!(stat_cost(&state, 3, 100), i64::MAX);
    }

    #[test]
    fn skill_inspection_opens_details_instead_of_changing_the_combat_selection() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.skill_templates.insert((0, 2), template(2, 0, 0));
        let mut ui = UiController::new(None);
        assert!(inspect_skill(&mut ui, &mut state, 2));
        assert_eq!(state.active_panel, ActivePanel::Skills);
        assert_eq!(ui.panel_ui.skill_row, Some(6));
        assert_eq!(ui.panel_ui.skill, Some(SkillSelection::Template(2)));
        assert!(state.item_dialog_open);
        assert_eq!(state.player.selected_skill, 0);
        assert!(!inspect_skill(&mut ui, &mut state, 3));
        close_context(&mut ui, &mut state);
        assert!(!state.item_dialog_open);
        assert_eq!(state.active_panel, ActivePanel::Skills);
        assert!(ui.panel_ui.skill.is_none());
    }
}

fn proficiency(value: u16) -> String {
    if value >= 1000 {
        "MAX".to_owned()
    } else if value % 10 == 0 {
        format!("{}%", value / 10)
    } else {
        format!("{}.{:01}%", value / 10, value % 10)
    }
}

pub(super) fn cooldown(milliseconds: i32) -> String {
    let milliseconds = milliseconds.max(0);
    if milliseconds % 1000 == 0 {
        (milliseconds / 1000).to_string()
    } else {
        format!("{}.{:03}", milliseconds / 1000, milliseconds % 1000)
            .trim_end_matches('0')
            .to_owned()
    }
}

pub(super) fn skill_summary(template: &SkillTemplate, skill: Option<&LearnedSkill>) -> String {
    match skill {
        Some(skill) if i16::from(skill.point) >= i16::from(template.max_point) => {
            "Đã đạt cấp tối đa".to_owned()
        }
        Some(skill) if template.skill_type == 4 => {
            format!("Thành thạo: ({})", proficiency(skill.cur_exp))
        }
        Some(skill) => next_level(template, Some(skill)).map_or_else(String::new, |next| {
            format!(
                "Cấp {} cần {} tiềm năng",
                next.point,
                amount(next.power_required)
            )
        }),
        None => next_level(template, None).map_or_else(
            || "Chưa học".to_owned(),
            |next| {
                format!(
                    "Đủ {} tiềm năng đến Sư phụ để học",
                    amount(next.power_required)
                )
            },
        ),
    }
}

pub(super) fn stat_name(index: u8) -> &'static str {
    match index {
        0 => "HP",
        1 => "KI",
        2 => "Sức đánh",
        3 => "Giáp",
        _ => "Chí mạng",
    }
}

pub(super) fn stat_gain(state: &GameState, index: u8) -> i64 {
    state
        .player
        .potential_gains
        .get(usize::from(index))
        .copied()
        .unwrap_or(1)
        .max(1)
        .into()
}

pub(super) use crate::stat_upgrade::stat_cost;

fn stat_title(state: &GameState, index: u8) -> String {
    let value = crate::stat_upgrade::value(state, index);
    format!(
        "{} gốc: {}{}",
        stat_name(index),
        format_number_vi(value),
        if index == 4 { "%" } else { "" }
    )
}

pub(super) fn inspect_skill(
    ui: &mut UiController,
    state: &mut GameState,
    template_id: i16,
) -> bool {
    let Some(index) = templates(state)
        .iter()
        .position(|template| template.id == template_id)
    else {
        return false;
    };
    state.active_panel = ActivePanel::Skills;
    ui.panel_ui.enter(ActivePanel::Skills);
    if !state.mod_config.classic_menu {
        ui.panel_ui.unified.skills_subtab = 1;
    }
    let row = index + 6;
    let area = SidebarLayout::new(ui.view).content;
    ui.panel_ui
        .list
        .set_offset(((row + 1) as f32 * ROW_HEIGHT - area.h).max(0.0));
    open(
        ui,
        state,
        SkillSelection::Template(template_id),
        row,
        area.y + (row + 1) as f32 * ROW_HEIGHT - ui.panel_ui.list.offset,
    );
    true
}

fn open(
    ui: &mut UiController,
    state: &mut GameState,
    selection: SkillSelection,
    row: usize,
    anchor_y: f32,
) {
    ui.panel_ui.skill = Some(selection);
    ui.panel_ui.skill_row = Some(row);
    ui.panel_ui.detail = ScrollState::default();
    ui.panel_ui.context_menu.open(anchor_y);
    state.item_dialog_open = true;
}

pub(super) fn activate_skill_row(
    ui: &mut UiController,
    state: &mut GameState,
    net: &mut NetworkSession,
    index: usize,
    anchor_y: f32,
) {
    let templates = templates(state);
    if index >= templates.len() + 6 {
        return;
    }
    ui.panel_ui.skill_row = Some(index);
    if state.player.dead {
        state.modal_notice = Some("Không thể thực hiện khi đã chết.".to_owned());
        return;
    }
    if index == 5 {
        open_intrinsic(state, net);
        return;
    }
    let selection = if index < 5 {
        let stat = index as u8;
        if state.player.potential < stat_cost(state, stat, 1)
            && !state.auto_stat.is_some_and(|auto| auto.index == stat)
        {
            state.modal_notice = Some(insufficient_potential(state, stat, 1));
            return;
        }
        if stat == 4 || stat < 3 && state.player.potential < stat_cost(state, stat, 10) {
            SkillSelection::ConfirmStat(stat)
        } else {
            SkillSelection::Stat(stat)
        }
    } else {
        SkillSelection::Template(templates[index - 6].id)
    };
    open(ui, state, selection, index, anchor_y);
}

pub(super) fn draw_skill_list(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let templates = templates(state);
    let length = (templates.len() + 6) as f32 * ROW_HEIGHT;
    let pointer_input = input(ui, false);
    let click = ui
        .panel_ui
        .list
        .update(layout.content, length, false, pointer_input);
    clip(ui, Some(layout.content));
    for index in 0..templates.len() + 6 {
        let row_layout = SkillRowLayout::new(layout.content, index, ui.panel_ui.list.offset);
        let row = row_layout.bounds;
        if !row.overlaps(&layout.content) {
            continue;
        }
        let selected = ui.panel_ui.skill_row == Some(index);
        let label = row_layout.label;
        draw_list_row_card(
            label,
            rgb(if index == 5 {
                if selected { 16776068 } else { 16765060 }
            } else if selected {
                16383818
            } else {
                15196114
            }),
        );
        draw_ui_texture(ui, assets, "mainImage/myTexture2dskill", row_layout.frame);
        let icon_id = match index {
            0 => 567,
            1 => 569,
            2 => 568,
            3 => 721,
            4 => 719,
            5 => {
                if state.player.intrinsic_description.is_empty() {
                    -1
                } else {
                    state.player.intrinsic_icon
                }
            }
            _ => templates[index - 6].icon_id,
        };
        draw_ui_icon(ui, assets, net, icon_id, row_layout.icon);
        clip(
            ui,
            Some(Rect::new(
                label.x + 10.0,
                layout.content.y,
                label.w - 14.0,
                layout.content.h,
            )),
        );
        if index < 5 {
            text(
                ui,
                &stat_title(state, index as u8),
                label.point() + vec2(10.0, 5.0),
                ROW_TITLE_SIZE,
                true,
                rgb(BOLD_BLUE),
                0,
            );
            let cost = if index == 4 {
                amount(stat_cost(state, index as u8, 1))
            } else {
                format_number_vi(stat_cost(state, index as u8, 1))
            };
            text(
                ui,
                &format!("{cost} tiềm năng: tăng {}", stat_gain(state, index as u8)),
                label.point() + vec2(10.0, 30.0),
                16.0,
                true,
                rgb(GREEN_TEXT),
                0,
            );
        } else if index == 5 {
            let description = if state.player.intrinsic_description.is_empty() {
                "Chưa có Nội Tại\nBấm vào để xem chi tiết"
            } else {
                &state.player.intrinsic_description
            };
            for (line, value) in lines(ui, description, 240.0, 16.0, false)
                .iter()
                .take(2)
                .enumerate()
            {
                text(
                    ui,
                    value,
                    label.point() + vec2(10.0, 6.0 + line as f32 * 24.0),
                    16.0,
                    false,
                    rgb(GREEN_TEXT),
                    0,
                );
            }
        } else {
            let template = &templates[index - 6];
            let skill = learned(state, template);
            let right = label.right() - 10.0;
            let name_width = skill.map_or(label.w - 20.0, |skill| {
                label.w - 30.0 - width(ui, &format!("Cấp: {}", skill.point), 16.0, false)
            });
            let clipped_top = row.y.max(layout.content.y);
            let clipped_height = (row.bottom().min(layout.content.bottom()) - clipped_top).max(0.0);
            clip(
                ui,
                Some(Rect::new(
                    label.x + 10.0,
                    clipped_top,
                    name_width,
                    clipped_height,
                )),
            );
            text(
                ui,
                &template.name,
                label.point() + vec2(10.0, 6.0),
                ROW_TITLE_SIZE,
                true,
                rgb(if skill.is_some() {
                    BOLD_BLUE
                } else {
                    BOLD_GREEN
                }),
                0,
            );
            clip(
                ui,
                Some(Rect::new(
                    label.x + 10.0,
                    clipped_top,
                    label.w - 20.0,
                    clipped_height,
                )),
            );
            if let Some(skill) = skill {
                text(
                    ui,
                    &format!("Cấp: {}", skill.point),
                    vec2(right, row.y + 6.0),
                    16.0,
                    false,
                    rgb(BLUE_INK),
                    1,
                );
            }
            if template.skill_type == 4
                && skill.is_some_and(|skill| i16::from(skill.point) < i16::from(template.max_point))
            {
                let value = skill.unwrap().cur_exp;
                let left = label.x + 10.0;
                text(
                    ui,
                    "Thành thạo: ",
                    vec2(left, row.y + 30.0),
                    16.0,
                    false,
                    rgb(GREEN_TEXT),
                    0,
                );
                text(
                    ui,
                    &format!("({})", proficiency(value)),
                    vec2(right, row.y + 30.0),
                    16.0,
                    false,
                    rgb(GREEN_TEXT),
                    1,
                );
                let bar_x = left + width(ui, "Thành thạo: ", 16.0, false);
                draw_rectangle(bar_x, row.y + 38.0, 100.0, 10.0, rgb(7169134));
                draw_rectangle(
                    bar_x,
                    row.y + 38.0,
                    f32::from(value.min(1000)) * 0.1,
                    10.0,
                    rgb(11992374),
                );
            } else {
                text(
                    ui,
                    &skill_summary(template, skill),
                    label.point() + vec2(10.0, 30.0),
                    16.0,
                    false,
                    rgb(GREEN_TEXT),
                    0,
                );
            }
        }
        clip(ui, Some(layout.content));
        if click.is_some_and(|point| row.contains(point)) {
            activate_skill_row(ui, state, net, index, row.y + ROW_HEIGHT);
        }
    }
    clip(ui, None);
    scroll_arrows(
        ui,
        assets,
        layout.content,
        ui.panel_ui.list.offset,
        length,
        1.0,
    );
}

fn open_intrinsic(state: &mut GameState, net: &mut NetworkSession) {
    if !net.send(build_open_intrinsic_menu()) {
        state.modal_notice =
            Some("Không thể mở nội tại vì mất kết nối. Vui lòng kết nối lại.".to_owned());
    }
}

type DetailLine = (String, bool, u32);

fn auto_caption(state: &GameState, index: u8) -> String {
    if state.auto_stat.is_some_and(|auto| auto.index == index) {
        "Tắt tự\ncộng".to_owned()
    } else {
        "Tự cộng".to_owned()
    }
}

fn insufficient_potential(state: &GameState, index: u8, count: i16) -> String {
    format!(
        "Bạn có {} tiềm năng. Cần {} tiềm năng để tăng.",
        format_number_vi(state.player.potential),
        format_number_vi(stat_cost(state, index, count))
    )
}

pub(super) fn send_stat_increase(
    state: &mut GameState,
    net: &mut NetworkSession,
    index: u8,
    count: i16,
) -> bool {
    if state.player.dead {
        state.modal_notice = Some("Không thể thực hiện khi đã chết.".to_owned());
    } else if state.player.potential < stat_cost(state, index, count) {
        state.modal_notice = Some(insufficient_potential(state, index, count));
    } else if net.send(build_increase_point(index as i8, count)) {
        return true;
    } else {
        state.modal_notice = Some("Chưa kết nối máy chủ. Chỉ số chưa được thay đổi.".to_owned());
    }
    false
}

pub(super) fn toggle_auto_stat(state: &mut GameState, index: u8) {
    if state.auto_stat.is_some_and(|auto| auto.index == index) {
        state.auto_stat = None;
        state.push_info_toast("Đã tắt tự cộng chỉ số.".to_owned());
    } else if !state.player.dead {
        state.auto_stat = Some(crate::stat_upgrade::AutoStat::new(index));
        state.push_info_toast(format!("Đã bật tự cộng {}.", stat_name(index)));
    }
}

fn skill_actions(
    state: &GameState,
    selection: SkillSelection,
    template: Option<&SkillTemplate>,
) -> Vec<(String, SkillAction)> {
    match selection {
        SkillSelection::Stat(index) => [1, 10, 100]
            .into_iter()
            .filter(|count| index == 3 || stat_cost(state, index, *count) <= state.player.potential)
            .map(|count| {
                (
                    format!(
                        "Tăng\n{} {}\n-{}",
                        i64::from(count) * stat_gain(state, index),
                        stat_name(index),
                        amount(stat_cost(state, index, count))
                    ),
                    SkillAction::Increase(count),
                )
            })
            .chain(std::iter::once((
                auto_caption(state, index),
                SkillAction::ToggleAuto,
            )))
            .collect(),
        SkillSelection::ConfirmStat(index) => vec![
            ("Tăng".to_owned(), SkillAction::Increase(1)),
            (auto_caption(state, index), SkillAction::ToggleAuto),
            ("Hủy".to_owned(), SkillAction::Close),
        ],
        SkillSelection::Template(_) => {
            let Some(template) = template else {
                return Vec::new();
            };
            let Some(skill) = learned(state, template) else {
                return vec![("Học".to_owned(), SkillAction::LearnInfo)];
            };
            if i16::from(skill.point) >= i16::from(template.max_point) {
                vec![
                    ("Gán ô\nphím tắt".to_owned(), SkillAction::Assign),
                    ("Đóng".to_owned(), SkillAction::Close),
                ]
            } else {
                vec![
                    ("Nâng cấp".to_owned(), SkillAction::UpgradeInfo),
                    ("Gán ô\nphím tắt".to_owned(), SkillAction::Assign),
                ]
            }
        }
        SkillSelection::Shortcut(_) => crate::state::SKILL_SHORTCUT_LABELS
            .iter()
            .enumerate()
            .map(|(slot, label)| (format!("Phím {label}"), SkillAction::Slot(slot)))
            .collect(),
    }
}

fn perform_skill_action(
    ui: &mut UiController,
    state: &mut GameState,
    net: &mut NetworkSession,
    selection: SkillSelection,
    action: SkillAction,
) {
    if matches!(action, SkillAction::Close) {
        close_context(ui, state);
        return;
    }
    if state.player.dead {
        close_context(ui, state);
        state.modal_notice = Some("Không thể thực hiện khi đã chết.".to_owned());
        return;
    }
    match (selection, action) {
        (
            SkillSelection::Stat(index) | SkillSelection::ConfirmStat(index),
            SkillAction::ToggleAuto,
        ) => {
            close_context(ui, state);
            toggle_auto_stat(state, index);
        }
        (SkillSelection::Template(id), SkillAction::Assign) => {
            if state
                .player
                .skills
                .iter()
                .any(|skill| skill.template_id == id)
            {
                ui.panel_ui.skill = Some(SkillSelection::Shortcut(id));
                ui.panel_ui.detail = ScrollState::default();
                ui.panel_ui.context_menu.open(0.0);
            }
        }
        (SkillSelection::Shortcut(id), SkillAction::Slot(slot)) => {
            let previous = state.player.skill_shortcuts;
            if state.player.assign_skill_shortcut(slot, id) {
                let values = state
                    .player
                    .skill_shortcut_templates()
                    .map(|shortcut| shortcut.and_then(|id| i8::try_from(id).ok()).unwrap_or(-1));
                if !net.send(crate::protocol::build_save_skill_shortcuts(values)) {
                    state.player.skill_shortcuts = previous;
                    state.modal_notice =
                        Some("Chưa kết nối máy chủ. Ô phím tắt chưa được thay đổi.".to_owned());
                }
            }
            close_context(ui, state);
        }
        (
            SkillSelection::Stat(index) | SkillSelection::ConfirmStat(index),
            SkillAction::Increase(count),
        ) => {
            close_context(ui, state);
            send_stat_increase(state, net, index, count);
        }
        (SkillSelection::Template(id), SkillAction::LearnInfo | SkillAction::UpgradeInfo) => {
            close_context(ui, state);
            let Some(template) = templates(state)
                .into_iter()
                .find(|template| template.id == id)
            else {
                return;
            };
            state.modal_notice = Some(if template.skill_type == 4 {
                if learned(state, &template).is_none() {
                    "Tới Whis (Hành tinh Bill) để học tuyệt kỹ.".to_owned()
                } else {
                    "Khi đạt tối đa thành thạo, hãy đến Whis (Hành tinh Bill) để nâng cấp tuyệt kỹ."
                        .to_owned()
                }
            } else if let Some(next) = next_level(&template, learned(state, &template)) {
                format!(
                    "Khi có {} tiềm năng, bạn sẽ được nâng cấp miễn phí {}. Ngoài ra bạn có thể mua Bí Kíp từ Urôn để học nhanh.",
                    amount(next.power_required),
                    next.more_info
                )
            } else {
                "Đã đạt cấp tối đa".to_owned()
            });
        }
        _ => {}
    }
}

fn skill_details(template: &SkillTemplate, skill: Option<&LearnedSkill>) -> Vec<DetailLine> {
    let mut result = vec![
        (template.name.clone(), true, 5449989),
        (template.description.clone(), false, GREEN_DETAIL),
        ("--".to_owned(), false, 0),
    ];
    let next = next_level(template, skill);
    let current = skill.and_then(|skill| {
        template
            .levels
            .iter()
            .find(|level| level.skill_id == skill.skill_id)
    });
    if let Some(skill) = skill {
        result.push((format!("Cấp độ: {}", skill.point), true, BOLD_BLUE));
    } else {
        result.push(("Chưa học".to_owned(), true, BOLD_BLUE));
    }
    if let Some(level) = current.or(next) {
        if skill.is_none() {
            result.push((
                format!("Để học cần {} tiềm năng", amount(level.power_required)),
                true,
                BOLD_GREEN,
            ));
        }
        if !template.damage_info.is_empty() {
            result.push((
                template.damage_info.replace('#', &level.damage.to_string()),
                false,
                BLUE_INK,
            ));
        }
        result.push((
            format!(
                "KI tiêu hao: {}{}",
                level.mana_use,
                if template.mana_use_type == 1 { "%" } else { "" }
            ),
            false,
            BLUE_INK,
        ));
        result.push((
            format!("Hồi chiêu: {}s", cooldown(level.cooldown_ms)),
            false,
            BLUE_INK,
        ));
    }
    if let Some(skill) = skill {
        result.push(("--".to_owned(), false, 0));
        if i16::from(skill.point) >= i16::from(template.max_point) {
            result.push(("Đã đạt cấp tối đa".to_owned(), true, 5449989));
        } else if let Some(next) = next {
            if template.skill_type != 4 {
                result.push((
                    format!("Cấp kế cần {} tiềm năng", amount(next.power_required)),
                    true,
                    BOLD_GREEN,
                ));
            }
            if !template.damage_info.is_empty() {
                result.push((
                    template.damage_info.replace('#', &next.damage.to_string()),
                    false,
                    GREEN_DETAIL,
                ));
            }
        }
    }
    result
}

pub(super) fn draw_skill_detail(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let Some(selection) = ui.panel_ui.skill else {
        return;
    };
    let templates = templates(state);
    let template = match selection {
        SkillSelection::Template(id) | SkillSelection::Shortcut(id) => {
            templates.iter().find(|template| template.id == id)
        }
        _ => None,
    };
    let actions = skill_actions(state, selection, template);
    let content = match selection {
        SkillSelection::Stat(index) => vec![
            (stat_title(state, index), true, BOLD_BLUE),
            (
                format!(
                    "Sử dụng {} tiềm năng",
                    format_number_vi(stat_cost(state, index, 1))
                ),
                false,
                BLUE_INK,
            ),
            (
                format!("để tăng {} {}", stat_gain(state, index), stat_name(index)),
                false,
                BLUE_INK,
            ),
        ],
        SkillSelection::ConfirmStat(index) => vec![(
            format!(
                "Bạn có muốn dùng {} tiềm năng để tăng {} {} không?",
                format_number_vi(stat_cost(state, index, 1)),
                stat_gain(state, index),
                stat_name(index),
            ),
            true,
            BLUE_INK,
        )],
        SkillSelection::Template(_) => {
            let Some(template) = template else {
                close_context(ui, state);
                return;
            };
            skill_details(template, learned(state, template))
        }
        SkillSelection::Shortcut(_) => {
            if template.is_none_or(|template| learned(state, template).is_none()) {
                close_context(ui, state);
                return;
            }
            Vec::new()
        }
    };
    let confirmation = matches!(selection, SkillSelection::ConfirmStat(_));
    let modern = unified_menu_ui::should_use_unified_menu(state.active_panel, state.mod_config.classic_menu);
    let captions = actions
        .iter()
        .map(|(caption, action)| match (modern, selection, action) {
            (true, SkillSelection::Stat(idx), SkillAction::Increase(n)) => format!(
                "+{} {}\n{} TN",
                format_number_vi(i64::from(*n) * stat_gain(state, idx)),
                stat_name(idx),
                format_number_vi(stat_cost(state, idx, *n)),
            ),
            (true, _, SkillAction::Assign) => "Gán phím tắt".to_owned(),
            _ => caption.clone(),
        })
        .collect::<Vec<_>>();
    let event = if modern {
        unified_menu_ui::skill_dialog_event(
            ui, state, assets, net, selection, template, &content, &captions,
        )
    } else {
        classic_skill_event(ui, assets, selection, confirmation, content, &captions)
    };
    let keyboard_slot =
        if ui.input_enabled.get() && matches!(selection, SkillSelection::Shortcut(_)) {
            crate::input::SKILL_SHORTCUT_KEYS
                .iter()
                .position(|key| is_key_pressed(*key))
        } else {
            None
        };
    let action = match event {
        Some(ContextMenuEvent::Dismiss) => {
            if !confirmation {
                close_context(ui, state);
            }
            return;
        }
        Some(ContextMenuEvent::Action(index)) => actions.get(index).map(|(_, action)| *action),
        None => keyboard_slot.map(SkillAction::Slot),
    };
    if let Some(action) = action {
        perform_skill_action(ui, state, net, selection, action);
    }
}

fn classic_skill_event(
    ui: &mut UiController,
    assets: &mut AssetStore,
    selection: SkillSelection,
    confirmation: bool,
    content: Vec<DetailLine>,
    captions: &[String],
) -> Option<ContextMenuEvent> {
    let rows: Vec<_> = content
        .into_iter()
        .flat_map(|(value, bold, color)| {
            let wrap_width = if confirmation {
                ContextMenuLayout::confirmation(ui.view, 0.0).detail.w - 40.0
            } else if matches!(color, GREEN_TEXT | GREEN_DETAIL) && !bold {
                260.0
            } else {
                340.0
            };
            lines(ui, &value, wrap_width, if bold { 19.0 } else { 16.0 }, bold)
                .into_iter()
                .map(move |line| (line, bold, color))
        })
        .collect();
    let menu = match selection {
        SkillSelection::Shortcut(_) => ContextMenuLayout::bottom(ui.view, captions.len()),
        SkillSelection::ConfirmStat(_) => {
            ContextMenuLayout::confirmation(ui.view, rows.len() as f32 * 24.0)
        }
        _ => ContextMenuLayout::new(
            ui.view,
            ui.panel_ui.context_menu.anchor_y,
            captions.len(),
            rows.len() as f32 * 24.0 + 36.0,
        ),
    };
    if !matches!(selection, SkillSelection::Shortcut(_)) {
        // Refined warm-parchment popup card matching the 8-tab menu aesthetic
        let d = menu.detail;
        rounded(
            Rect::new(d.x + 3.0, d.y + 4.0, d.w, d.h),
            12.0,
            Color::from_rgba(0, 0, 0, 72),
        );
        rounded(d, 11.0, Color::from_rgba(92, 46, 16, 255));
        rounded(
            Rect::new(
                d.x + 2.5,
                d.y + 2.5,
                (d.w - 5.0).max(4.0),
                (d.h - 5.0).max(4.0),
            ),
            9.0,
            Color::from_rgba(255, 249, 236, 255),
        );
        draw_line(
            d.x + 12.0,
            d.y + 4.0,
            d.right() - 12.0,
            d.y + 4.0,
            1.5,
            Color::from_rgba(255, 255, 255, 220),
        );
        let area = Rect::new(
            menu.detail.x + 12.0,
            menu.detail.y + 16.0,
            menu.detail.w - 24.0,
            menu.detail.h - 32.0,
        );
        let length = rows.len() as f32 * 24.0;
        let pointer_input = input(ui, false);
        ui.panel_ui
            .detail
            .update(area, length, false, pointer_input);
        clip(ui, Some(area));
        for (index, (line, bold, color)) in rows.iter().enumerate() {
            let top = area.y + index as f32 * 24.0 - ui.panel_ui.detail.offset;
            if line == "--" {
                draw_line(
                    menu.detail.x + 22.0,
                    top + 11.0,
                    menu.detail.right() - 22.0,
                    top + 11.0,
                    1.5,
                    Color::from_rgba(216, 150, 82, 220),
                );
            } else {
                text(
                    ui,
                    line,
                    vec2(menu.detail.center().x, top),
                    if *bold { 18.0 } else { 15.5 },
                    *bold,
                    rgb(*color),
                    2,
                );
            }
        }
        clip(ui, None);
        scrollbar(ui, area, ui.panel_ui.detail.offset, length, 1.0);
    }
    draw_context_actions(ui, assets, menu, captions)
}
