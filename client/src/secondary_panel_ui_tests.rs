use super::*;
use crate::state::{ShopState, ShopTab, ZoneEntry};

fn state_with_shop() -> GameState {
    let mut state = GameState::new("offline".to_owned(), 14445);
    state.active_panel = ActivePanel::Shop;
    state.shop = Some(ShopState {
        tabs: (0..2)
            .map(|_| ShopTab {
                offers: (0..30)
                    .map(|index| ShopOffer {
                        template_id: 13 + index,
                        gold_cost: 100,
                        quantity: 1,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    state
}

#[test]
fn shop_actions_follow_csharp_currency_modes_and_native_indices() {
    let mut offer = ShopOffer {
        template_id: 999,
        gold_cost: 1_000_001,
        gem_cost: 5,
        ..Default::default()
    };
    let actions = shop_actions(0, 7, &offer);
    assert!(actions[0].caption.contains("1.000.001 vàng"));
    assert!(actions[1].caption.contains("5 ngọc"));
    assert_eq!(
        actions
            .iter()
            .map(|action| (action.purchase_type, action.item_id))
            .collect::<Vec<_>>(),
        vec![(0, 999), (1, 999)]
    );
    offer.special_cost = 20;
    assert_eq!(
        (
            shop_actions(3, 7, &offer)[0].purchase_type,
            shop_actions(3, 7, &offer)[0].item_id
        ),
        (3, 999)
    );
    assert_eq!(
        shop_actions(4, 7, &offer)
            .iter()
            .map(|action| (action.purchase_type, action.item_id))
            .collect::<Vec<_>>(),
        vec![(0, 7), (1, 7), (2, 7)]
    );
    assert_eq!(
        shop_actions(8, 7, &offer)
            .iter()
            .map(|action| (action.purchase_type, action.item_id))
            .collect::<Vec<_>>(),
        vec![(0, 7), (1, 7)]
    );
    offer.listing_id = 99;
    offer.is_own = false;
    assert_eq!(
        shop_actions(2, 7, &offer)
            .iter()
            .map(|action| (action.purchase_type, action.item_id))
            .collect::<Vec<_>>(),
        vec![(103, 99)]
    );
    offer.is_own = true;
    assert_eq!(
        shop_actions(2, 7, &offer)
            .iter()
            .map(|action| (action.purchase_type, action.item_id))
            .collect::<Vec<_>>(),
        vec![(101, 99), (102, 99), (105, 99)]
    );
    offer.gold_cost = 0;
    offer.gem_cost = 0;
    assert_eq!(shop_actions(0, 7, &offer)[0].purchase_type, 0);
    offer.potential_cost = 10_000;
    assert_eq!(shop_actions(1, 7, &offer)[0].purchase_type, 3);
    offer.template_id = -1;
    assert!(shop_actions(0, 7, &offer).is_empty());
    assert!(shop_actions(3, 7, &offer).is_empty());
}

#[test]
fn inspecting_the_last_shop_item_only_opens_the_native_menu() {
    let mut state = state_with_shop();
    let mut ui = UiController::new(None);
    ui.panel_ui.list.set_offset(200.0);
    assert!(inspect_shop_offer(&mut ui, &mut state, 0, 29));
    assert_eq!(state.shop.as_ref().unwrap().selected_offer, Some(29));
    assert!(state.item_dialog_open);
    let selected = ui.panel_ui.shop.unwrap();
    assert_eq!(
        (selected.tab, selected.slot, selected.template_id),
        (0, 29, 42)
    );
    assert!(!inspect_shop_offer(&mut ui, &mut state, 0, 30));
    assert!(!inspect_shop_offer(&mut ui, &mut state, 99, 0));
    close_context(&mut ui, &mut state);
    assert_eq!(state.active_panel, ActivePanel::Shop);
    assert!(!state.item_dialog_open);
    assert!(ui.panel_ui.shop.is_none());
}

#[test]
fn shop_tabs_restore_individual_scroll_and_clear_the_old_item_menu() {
    let mut state = state_with_shop();
    let mut ui = UiController::new(None);
    ui.panel_ui.enter(ActivePanel::Shop);
    ui.panel_ui.list.set_offset(504.0);
    inspect_shop_offer(&mut ui, &mut state, 0, 15);
    change_shop_tab(&mut ui, &mut state, 1);
    assert_eq!(ui.panel_ui.list.offset, 0.0);
    assert!(!state.item_dialog_open);
    assert_eq!(state.shop.as_ref().unwrap().selected_offer, None);
    ui.panel_ui.list.set_offset(48.0);
    change_shop_tab(&mut ui, &mut state, 0);
    assert_eq!(ui.panel_ui.list.offset, 504.0);
    assert_eq!(state.shop.as_ref().unwrap().active_tab, 0);
}

#[test]
fn buying_sends_one_native_packet_without_spending_currency_or_granting_an_item() {
    let mut state = state_with_shop();
    state.player.gold = 10_000;
    state.shop.as_mut().unwrap().tabs[0].offers[29].gem_cost = 123;
    let selected = ShopSelection {
        tab: 0,
        slot: 29,
        template_id: 42,
        shop_type: 0,
    };
    let (mut net, sent) = NetworkSession::local();
    assert!(buy_selected(&mut state, &mut net, selected, 1));
    assert_eq!(sent.try_recv().unwrap(), build_buy_shop_item(1, 42));
    assert!(sent.try_recv().is_err());
    assert_eq!(state.player.gold, 10_000);
    assert!(state.player.inventory.is_empty());
    assert!(buy_selected(&mut state, &mut net, selected, 2));
    assert!(matches!(
        state.typed_input.as_ref().map(|f| &f.submit_action),
        Some(crate::state::TypedInputAction::AutoBuyShop {
            purchase_type: 0,
            item_id: 42,
            ..
        })
    ));
    assert!(!buy_selected(&mut state, &mut net, selected, 4));
    state.shop.as_mut().unwrap().tabs[0].offers[29].template_id = 100;
    assert!(!buy_selected(&mut state, &mut net, selected, 0));
    assert!(sent.try_recv().is_err());
}

#[test]
fn failed_shop_send_preserves_inspection_and_server_owned_state() {
    let mut state = state_with_shop();
    state.player.gold = 1000;
    let mut ui = UiController::new(None);
    inspect_shop_offer(&mut ui, &mut state, 0, 0);
    let mut net = NetworkSession::new();
    assert!(!buy_selected(
        &mut state,
        &mut net,
        ui.panel_ui.shop.unwrap(),
        0
    ));
    assert!(state.item_dialog_open);
    assert_eq!(state.active_panel, ActivePanel::Shop);
    assert_eq!(state.player.gold, 1000);
}

#[test]
fn zone_selection_uses_the_server_zone_byte_even_after_row_twenty() {
    let mut state = state_with_shop();
    state.active_panel = ActivePanel::ZoneList;
    state.player.hp = 10;
    state.zones = (0..30)
        .map(|index| ZoneEntry {
            zone_id: 200 + index,
            ..Default::default()
        })
        .collect();
    let (mut net, sent) = NetworkSession::local();
    assert!(change_zone(&mut state, &mut net, 29));
    let packet = sent.try_recv().unwrap();
    assert_eq!(packet.command, 21);
    assert_eq!(packet.payload.as_ref(), &[229]);
    assert_eq!(state.active_panel, ActivePanel::None);
    assert!(sent.try_recv().is_err());
}

#[test]
fn dead_loading_invalid_or_disconnected_zone_requests_do_not_send_or_dismiss() {
    let mut state = state_with_shop();
    state.active_panel = ActivePanel::ZoneList;
    state.zones.push(ZoneEntry {
        zone_id: 5,
        ..Default::default()
    });
    let (mut net, sent) = NetworkSession::local();
    state.player.hp = 0;
    assert!(!change_zone(&mut state, &mut net, 0));
    state.player.hp = 1;
    state.map.is_loading = true;
    assert!(!change_zone(&mut state, &mut net, 0));
    state.map.is_loading = false;
    assert!(!change_zone(&mut state, &mut net, 9));
    assert!(sent.try_recv().is_err());
    assert!(!change_zone(&mut state, &mut NetworkSession::new(), 0));
    assert_eq!(state.active_panel, ActivePanel::ZoneList);
}

#[test]
fn keyboard_navigation_and_list_geometry_reach_every_row_without_truncation() {
    assert_eq!(navigate_row(None, 30, 1, None), Some(0));
    assert_eq!(navigate_row(None, 30, -1, None), Some(29));
    assert_eq!(navigate_row(Some(2), 30, 8, None), Some(10));
    assert_eq!(navigate_row(Some(2), 30, 0, Some(true)), Some(29));
    assert_eq!(navigate_row(Some(29), 30, 0, Some(false)), Some(0));
    assert_eq!(navigate_row(Some(20), 0, 1, Some(true)), None);
    let area = Rect::new(4.0, 160.0, 342.0, 200.0);
    let row = row_at(area, 29, 29.0 * ROW_HEIGHT);
    assert_eq!(row.y, area.y);
    assert!(row.overlaps(&area));
}

#[test]
fn inspecting_shop_items_applies_live_character_preview_and_reverts_on_close() {
    use crate::state::ItemTemplate;

    let mut state = state_with_shop();
    state.player.head = 64;
    state.player.body = 14;
    state.player.leg = 15;
    state.player.bag = 255;

    // Tab 0 slot 0: Costume (type 5) with explicit appearance parts from server packet.
    state.shop.as_mut().unwrap().tabs[0].offers[0] = ShopOffer {
        template_id: 1813,
        gold_cost: 1000,
        quantity: 1,
        head: 2340,
        body: 2341,
        leg: 2342,
        bag: -1,
        ..Default::default()
    };
    // Tab 0 slot 1: Back accessory (type 11) where server omits has_appearance (-1) and client uses template.part.
    state.item_templates.insert(
        1814,
        ItemTemplate {
            id: 1814,
            item_type: 11,
            part: 144,
            name: "Vạn Hồn Phiên".to_owned(),
            ..Default::default()
        },
    );
    state.shop.as_mut().unwrap().tabs[0].offers[1] = ShopOffer {
        template_id: 1814,
        gold_cost: 500,
        quantity: 1,
        ..Default::default()
    };
    // Tab 0 slot 2: Armor shirt (type 0) and slot 3: Pants (type 1).
    state.item_templates.insert(
        200,
        ItemTemplate {
            id: 200,
            item_type: 0,
            part: 99,
            name: "Áo Thần".to_owned(),
            ..Default::default()
        },
    );
    state.item_templates.insert(
        201,
        ItemTemplate {
            id: 201,
            item_type: 1,
            part: 100,
            name: "Quần Thần".to_owned(),
            ..Default::default()
        },
    );
    state.shop.as_mut().unwrap().tabs[0].offers[2] = ShopOffer {
        template_id: 200,
        gold_cost: 100,
        quantity: 1,
        ..Default::default()
    };
    state.shop.as_mut().unwrap().tabs[0].offers[3] = ShopOffer {
        template_id: 201,
        gold_cost: 100,
        quantity: 1,
        ..Default::default()
    };
    // Tab 0 slot 4: Non-appearance consumable (no preview parts).
    state.shop.as_mut().unwrap().tabs[0].offers[4] = ShopOffer {
        template_id: 190,
        gold_cost: 10,
        quantity: 1,
        ..Default::default()
    };

    let mut ui = UiController::new(None);
    assert!(inspect_shop_offer(&mut ui, &mut state, 0, 0));
    assert_eq!(
        (
            state.effective_player_head(),
            state.effective_player_body(),
            state.effective_player_leg(),
            state.effective_player_bag(),
        ),
        (2340, 2341, 2342, 255)
    );
    // Real server-synced fields remain intact.
    assert_eq!(
        (state.player.head, state.player.body, state.player.leg, state.player.bag),
        (64, 14, 15, 255)
    );

    // Selecting a back accessory stacks on top of the previewed costume like C# Char.setPartTemp.
    assert!(inspect_shop_offer(&mut ui, &mut state, 0, 1));
    assert_eq!(
        (
            state.effective_player_head(),
            state.effective_player_body(),
            state.effective_player_leg(),
            state.effective_player_bag(),
        ),
        (2340, 2341, 2342, 144)
    );

    // Selecting a non-appearance item preserves the active preview (exact C# setPartTemp(-1,-1,-1,-1) no-op).
    assert!(inspect_shop_offer(&mut ui, &mut state, 0, 4));
    assert_eq!(state.effective_player_head(), 2340);
    assert_eq!(state.effective_player_bag(), 144);

    // Armor template fallback updates body and leg independently.
    assert!(inspect_shop_offer(&mut ui, &mut state, 0, 2));
    assert!(inspect_shop_offer(&mut ui, &mut state, 0, 3));
    assert_eq!(
        (state.effective_player_body(), state.effective_player_leg()),
        (99, 100)
    );

    // Dismissing the buy popup keeps the preview while still inside Shop.
    close_context(&mut ui, &mut state);
    assert_eq!(state.effective_player_head(), 2340);
    assert_eq!(state.effective_player_bag(), 144);

    // Closing the Shop immediately restores the real character appearance.
    state.active_panel = ActivePanel::None;
    assert_eq!(
        (
            state.effective_player_head(),
            state.effective_player_body(),
            state.effective_player_leg(),
            state.effective_player_bag(),
        ),
        (64, 14, 15, 255)
    );
}
