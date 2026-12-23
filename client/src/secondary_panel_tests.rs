use super::*;
use nro_protocol::MessageWriter;

fn state() -> GameState {
    GameState::new("offline".to_owned(), 14445)
}

#[test]
fn mabu_egg_status_uses_home_npc_and_removal_hides_it() {
    let mut state = state();
    state.map.map_id = 22;
    state.player.gender = 1;
    state.map.npcs.push(NpcEntity {
        index: 4,
        template_id: 3,
        ..Default::default()
    });
    let mut writer = MessageWriter::new();
    writer.write_i16(50);
    writer.write_u8(1);
    writer.write_i16(4664);
    writer.write_u8(0);
    writer.write_i32(20);
    let packet = writer.into_message(-122);
    handle_mabu_egg_status(&mut state, &packet).unwrap();
    handle_mabu_egg_status(&mut state, &packet).unwrap();
    assert_eq!(state.map.npcs.len(), 2);
    let egg_npc = state.map.npcs[1].clone();
    assert_eq!((egg_npc.index, egg_npc.x, egg_npc.y), (5, 700, 339));
    assert_eq!(state.mabu_egg_at(&egg_npc).unwrap().image_id, 4664);
    handle_mabu_egg_or_misc(&mut state, &Message::new(-117, vec![101])).unwrap();
    assert!(state.mabu_egg_at(&egg_npc).is_none());
}

fn finish_offer(writer: &mut MessageWriter, appearance: bool) {
    writer.write_u8(1);
    writer.write_u8(48);
    writer.write_u16(100);
    writer.write_u8(1);
    writer.write_u8(u8::from(appearance));
    if appearance {
        for part in [10, 20, 30, 40] {
            writer.write_i16(part);
        }
    }
}

#[test]
fn zone_ranks_do_not_shift_the_following_zones_or_truncate_the_list() {
    let mut writer = MessageWriter::new();
    writer.write_u8(30);
    for index in 0..30 {
        writer.write_u8(200 + index);
        writer.write_u8(index % 3);
        writer.write_i8(12);
        writer.write_i8(15);
        writer.write_u8(u8::from(index == 0));
        if index == 0 {
            writer.write_utf("Người thứ nhất").unwrap();
            writer.write_i32(123);
            writer.write_utf("Người thứ hai").unwrap();
            writer.write_i32(456);
        }
    }
    let mut state = state();
    handle_zone_list(&mut state, &writer.into_message(29)).unwrap();
    assert_eq!(state.zones.len(), 30);
    assert_eq!(state.zones[29].zone_id, 229);
    assert_eq!(state.zones[1].current_players, 12);
    assert_eq!(
        state.zones[0].ranks.as_ref().unwrap()[1],
        ("Người thứ hai".to_owned(), 456)
    );
    assert_eq!(state.active_panel, ActivePanel::ZoneList);
}

#[test]
fn zone_response_updates_data_without_reopening_a_dismissed_loading_panel() {
    let mut state = state();
    let (mut net, outgoing) = NetworkSession::local();
    crate::render::toggle_panel(&mut state, &mut net, ActivePanel::ZoneList);
    assert_eq!(state.active_panel, ActivePanel::ZoneList);
    assert!(outgoing.try_recv().is_ok());
    state.active_panel = ActivePanel::Inventory;
    handle_zone_list(&mut state, &Message::new(29, vec![0])).unwrap();
    assert_eq!(state.active_panel, ActivePanel::Inventory);
    assert!(state.zone_list_request.is_none());
}

#[test]
fn truncated_zone_list_preserves_the_last_valid_list_and_panel() {
    let mut state = state();
    state.zones.push(ZoneEntry {
        zone_id: 42,
        ..Default::default()
    });
    state.active_panel = ActivePanel::Inventory;
    assert!(handle_zone_list(&mut state, &Message::new(29, vec![2, 0, 0, 1, 15, 0])).is_err());
    assert_eq!(state.zones.len(), 1);
    assert_eq!(state.zones[0].zone_id, 42);
    assert_eq!(state.active_panel, ActivePanel::Inventory);
}

#[test]
fn shops_keep_empty_slots_wide_prices_and_appearance_without_buying() {
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_u8(1);
    writer.write_utf("Trang\nbị").unwrap();
    writer.write_u8(2);
    writer.write_i16(-1);
    writer.write_i16(299);
    writer.write_i64(8_000_000_001);
    writer.write_i64(999_999);
    finish_offer(&mut writer, true);
    let mut state = state();
    state.item_dialog_open = true;
    handle_shop_open(&mut state, &writer.into_message(-44)).unwrap();
    let shop = state.shop.as_ref().unwrap();
    assert_eq!(shop.tabs[0].name, "Trang\nbị");
    assert_eq!(shop.tabs[0].offers.len(), 2);
    assert_eq!(shop.tabs[0].offers[0].template_id, -1);
    let offer = &shop.tabs[0].offers[1];
    assert_eq!(offer.gold_cost, 8_000_000_001);
    assert_eq!(offer.gem_cost, 999_999);
    assert_eq!(offer.options[0].option_id, 48);
    assert_eq!(offer.options[0].param, 100);
    assert_eq!(
        (offer.head, offer.body, offer.leg, offer.bag),
        (10, 20, 30, 40)
    );
    assert_eq!(shop.selected_offer, None);
    assert!(!state.item_dialog_open);
}

#[test]
fn every_native_shop_wire_format_is_read_without_turning_special_cost_into_gems() {
    for shop_type in [1, 2, 3, 4, 8] {
        let mut writer = MessageWriter::new();
        writer.write_u8(shop_type);
        writer.write_u8(1);
        writer.write_utf("Cửa hàng").unwrap();
        if shop_type == 2 {
            writer.write_u8(7);
        }
        writer.write_u8(1);
        writer.write_i16(13);
        match shop_type {
            1 => writer.write_i64(12_000_000_000),
            2 => {
                writer.write_i16(999);
                writer.write_i64(10);
                writer.write_i64(-1);
                writer.write_i8(2);
                writer.write_i32(20);
                writer.write_i8(1);
            }
            3 => {
                writer.write_i16(1234);
                writer.write_i64(9_000_000_000);
            }
            4 => writer.write_utf("Vật phẩm hoàn trả").unwrap(),
            8 => {
                writer.write_i64(500);
                writer.write_i64(0);
                writer.write_i64(1_000_000);
            }
            _ => unreachable!(),
        }
        finish_offer(&mut writer, false);
        let mut state = state();
        handle_shop_open(&mut state, &writer.into_message(-44)).unwrap();
        let tab = &state.shop.as_ref().unwrap().tabs[0];
        let offer = &tab.offers[0];
        assert_eq!(offer.options[0].param, 100);
        assert!(offer.is_new);
        assert_eq!(offer.head, -1);
        match shop_type {
            1 => assert_eq!(offer.potential_cost, 12_000_000_000),
            2 => {
                assert_eq!(tab.page_count, 7);
                assert_eq!(offer.listing_id, 999);
                assert_eq!(offer.quantity, 20);
                assert!(offer.is_own);
                assert_eq!(offer.buy_type, 2);
            }
            3 => {
                assert_eq!(offer.special_cost, 9_000_000_000);
                assert_eq!(offer.icon_id, 1234);
                assert_eq!(offer.gem_cost, 0);
            }
            4 => assert_eq!(offer.reason, "Vật phẩm hoàn trả"),
            8 => assert_eq!(offer.quantity, 1_000_000),
            _ => unreachable!(),
        }
    }
}

#[test]
fn malformed_shop_packets_do_not_replace_a_valid_shop_or_close_inspection() {
    let mut state = state();
    state.shop = Some(ShopState {
        shop_type: 3,
        ..Default::default()
    });
    state.item_dialog_open = true;
    state.active_panel = ActivePanel::Skills;
    for bytes in [vec![7, 0], vec![0, 1], vec![0, 0, 255]] {
        assert!(handle_shop_open(&mut state, &Message::new(-44, bytes)).is_err());
        assert_eq!(state.shop.as_ref().unwrap().shop_type, 3);
        assert!(state.item_dialog_open);
        assert_eq!(state.active_panel, ActivePanel::Skills);
    }
}

fn stats_packet(subject: u8, available: bool, rows: &[(&str, &str)]) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_u8(subject);
    writer.write_bool(available);
    writer.write_u8(rows.len() as u8);
    for (label, value) in rows {
        writer.write_utf(label).unwrap();
        writer.write_utf(value).unwrap();
    }
    writer.into_message(111)
}

#[test]
fn detailed_stats_use_version_subject_availability_and_label_value_pairs() {
    let mut state = state();
    handle_detailed_stats(
        &mut state,
        &stats_packet(
            0,
            true,
            &[("Sức đánh", "12.345.678.900"), ("Sét Thần", "+100%")],
        ),
    )
    .unwrap();
    handle_detailed_stats(&mut state, &stats_packet(1, false, &[])).unwrap();
    let master = state.detailed_stats[0].as_ref().unwrap();
    assert!(master.available);
    assert_eq!(master.rows.len(), 2);
    assert_eq!(
        master.rows[0],
        ("Sức đánh".to_owned(), "12.345.678.900".to_owned())
    );
    assert!(!state.detailed_stats[1].as_ref().unwrap().available);
    assert!(state.detailed_stats[1].as_ref().unwrap().rows.is_empty());
}

#[test]
fn detailed_stats_count_gohan_in_all_body_slots_as_equipment_changes() {
    let mut state = state();
    let body_update = |equipped_slots: &[u8]| {
        let mut writer = MessageWriter::new();
        writer.write_u8(0);
        writer.write_i16(0);
        writer.write_u8(6);
        for slot in 0..6 {
            if slot == 1 || equipped_slots.contains(&slot) {
                writer.write_i16(1);
                writer.write_i64(1);
                writer.write_utf("").unwrap();
                writer.write_utf("").unwrap();
                writer.write_u8(2);
                let options = if slot == 1 { [263, 233] } else { [233, 234] };
                for option_id in options {
                    writer.write_item_option_id(option_id);
                    writer.write_u16(0);
                }
            } else {
                writer.write_i16(-1);
            }
        }
        writer.into_message(-37).with_extended_item_options(true)
    };
    handle_body_update(&mut state, &body_update(&[0, 3, 4, 5])).unwrap();
    let packet = stats_packet(0, true, &[("Set Gohan", "1/5 món"), ("HP", "100")]);
    handle_detailed_stats(&mut state, &packet).unwrap();
    assert_eq!(
        state.detailed_stat_rows(0).next(),
        Some(("Set Gohan", "3/5 món"))
    );

    handle_body_update(&mut state, &body_update(&[0, 4, 5])).unwrap();
    assert_eq!(
        state.detailed_stat_rows(0).next(),
        Some(("Set Gohan", "2/5 món"))
    );
    handle_body_update(&mut state, &body_update(&[5])).unwrap();
    assert_eq!(state.detailed_stat_rows(0).next(), Some(("HP", "100")));

    let packet = stats_packet(0, true, &[("Sét kích hoạt", "Không có")]);
    handle_detailed_stats(&mut state, &packet).unwrap();
    handle_body_update(&mut state, &body_update(&[4, 5])).unwrap();
    assert_eq!(
        state.detailed_stat_rows(0).next(),
        Some(("Sét Gohan", "1/5 món"))
    );
}

#[test]
fn invalid_detailed_stats_preserve_the_previous_snapshot() {
    let mut state = state();
    handle_detailed_stats(&mut state, &stats_packet(0, true, &[("HP", "100")])).unwrap();
    let mut invalid = vec![
        Message::new(111, vec![2, 0, 0, 0]),
        Message::new(111, vec![1, 2, 0, 0]),
        Message::new(111, vec![1, 0, 1, 0]),
        Message::new(111, vec![1, 0, 0, 1]),
        Message::new(111, vec![1, 0, 1, 65]),
        Message::new(111, vec![1, 0, 0, 0, 1]),
        stats_packet(0, true, &[(&"a".repeat(65), "1")]),
        stats_packet(0, true, &[("HP", &"a".repeat(97))]),
        stats_packet(0, true, &[(&"😀".repeat(33), "1")]),
    ];
    let valid = stats_packet(0, true, &[("HP", "200")]);
    invalid.push(Message::new(
        111,
        valid.payload[..valid.payload.len() - 1].to_vec(),
    ));
    for packet in invalid {
        assert!(handle_detailed_stats(&mut state, &packet).is_err());
        assert_eq!(state.detailed_stats[0].as_ref().unwrap().rows[0].1, "100");
    }
}

#[test]
fn disconnect_drops_both_stat_subjects_before_another_account_can_open_the_panel() {
    let mut state = state();
    handle_detailed_stats(&mut state, &stats_packet(0, true, &[("HP", "100")])).unwrap();
    handle_detailed_stats(&mut state, &stats_packet(1, true, &[("HP", "200")])).unwrap();
    crate::login::connection_failed(&mut state, "offline test");
    assert!(state.detailed_stats.iter().all(Option::is_none));
}
