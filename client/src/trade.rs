//! Player trades (command -86). Only the server opens and settles a trade.
use crate::{
    fleet_automation::is_item_server_tradeable,
    network::NetworkSession,
    protocol::build_trade,
    state::{ActivePanel, GameState, TradeState},
};
use std::time::Duration;

// Matches TRADE_INVITE_COOLDOWN in nro-server. The server also checks this on accept.
const INVITE_LIFETIME: Duration = Duration::from_secs(30);

pub(crate) fn player_name(state: &GameState, id: i32) -> String {
    state
        .remote_players
        .get(&id)
        .filter(|player| !player.name.is_empty())
        .map_or_else(|| format!("Người chơi #{id}"), |player| player.name.clone())
}

pub(crate) fn invite(state: &mut GameState, net: &mut NetworkSession, id: i32) {
    if state.trade.partner_id.is_some() || state.trade.pending_invite_from.is_some() {
        return;
    }
    if net.send(build_trade(0, id, -1, 0)) {
        let name = player_name(state, id);
        state.push_info_toast(format!("Đã gửi lời mời giao dịch đến {name}"));
        if state.active_panel == ActivePanel::PlayerMenu {
            state.active_panel = ActivePanel::None;
        }
    } else {
        state.push_info_toast("Không gửi được lời mời giao dịch".to_owned());
    }
}

pub(crate) fn poll_invite(state: &mut GameState) {
    if state.trade.partner_id.is_some() && state.active_panel == ActivePanel::None {
        // Another server-driven panel may have temporarily covered the session.
        state.active_panel = ActivePanel::Trade;
    }
    if state.trade.pending_invite_from.is_none() {
        return;
    }
    if state
        .trade
        .invite_received_at
        .is_some_and(|at| at.elapsed() >= INVITE_LIFETIME)
    {
        clear(state);
        state.push_info_toast("Lời mời giao dịch đã hết hạn".to_owned());
    }
}

// Pending invites live in the HUD. Only an Open packet may enter the trade panel.
pub(crate) fn visible_invite(state: &GameState) -> Option<i32> {
    state.trade.pending_invite_from.filter(|_| {
        state.mod_config.auto_trade_task.is_none()
            && state.active_panel == ActivePanel::None
            && !state.chat_input_open
            && !state.map.is_loading
            && state.transport.time_transport.is_none()
            && !state.dead_menu_open
            && state.typed_input.is_none()
            && state.modal_notice.is_none()
            && state.pending_item_confirmation.is_none()
            && state.pending_bag_discard.is_none()
            && state.consignment_draft.is_none()
    })
}

pub(crate) fn clear(state: &mut GameState) {
    state.trade = TradeState::default();
    if state.active_panel == ActivePanel::Trade {
        state.active_panel = ActivePanel::None;
    }
}

pub(crate) fn accept_invite(state: &mut GameState, net: &mut NetworkSession) {
    let Some(id) = state.trade.pending_invite_from else {
        return;
    };
    if net.send(build_trade(1, id, -1, 0)) {
        // The server may reject expired invites with a notice instead of an Open.
        clear(state);
    } else {
        state.push_info_toast("Không gửi được phản hồi giao dịch".to_owned());
    }
}

pub(crate) fn cancel(state: &mut GameState, net: &mut NetworkSession) {
    if !net.send(build_trade(3, -1, -1, 0)) && state.trade.partner_id.is_some() {
        state.push_info_toast("Không gửi được yêu cầu hủy, hãy thử lại".to_owned());
        return;
    }
    if state.trade.partner_id.is_some() && state.mod_config.auto_trade_task.is_some() {
        crate::fleet_automation::stop_auto_trade_and_sell(state);
    }
    clear(state);
}

impl TradeState {
    pub(crate) fn can_edit(&self) -> bool {
        self.partner_id.is_some() && !self.my_locked
    }

    pub(crate) fn can_confirm(&self) -> bool {
        self.partner_id.is_some() && self.my_locked && self.partner_locked && !self.my_confirmed
    }

    pub(crate) fn offered(&self, slot: usize) -> i64 {
        self.my_items
            .iter()
            .find(|(index, _)| *index as usize == slot)
            .map_or(0, |(_, item)| item.quantity)
    }
}

pub(crate) fn offer_gold(state: &mut GameState, net: &mut NetworkSession, amount: i64) -> bool {
    if !state.trade.can_edit() {
        return false;
    }
    if !(0..=state.player.gold).contains(&amount) {
        state.push_info_toast("Số vàng giao dịch không hợp lệ hoặc vượt số dư".to_owned());
        return false;
    }
    if !net.send(build_trade(2, -1, -1, amount)) {
        state.push_info_toast("Không gửi được số vàng giao dịch".to_owned());
        return false;
    }
    state.trade.my_gold = amount;
    true
}

pub(crate) fn offer_item(
    state: &mut GameState,
    net: &mut NetworkSession,
    slot: usize,
    amount: i64,
) -> bool {
    if !state.trade.can_edit() {
        return false;
    }
    let Ok(index) = i8::try_from(slot) else {
        state.push_info_toast("Ô hành trang này không hỗ trợ giao dịch".to_owned());
        return false;
    };
    let Some(item) = state.player.inventory.get(slot).and_then(Option::as_ref) else {
        return false;
    };
    if !is_item_server_tradeable(item, state) {
        state.push_info_toast("Không thể giao dịch vật phẩm này".to_owned());
        return false;
    }
    if amount <= 0 || amount > item.quantity.saturating_sub(state.trade.offered(slot)) {
        state.push_info_toast("Không đủ số lượng vật phẩm để giao dịch".to_owned());
        return false;
    }
    if !net.send(build_trade(2, -1, index, amount)) {
        state.push_info_toast("Không gửi được vật phẩm giao dịch".to_owned());
        return false;
    }
    // The server accumulates item quantities per slot, but replaces gold.
    // Leave the bag unchanged until its authoritative update arrives.
    if let Some((_, previous)) = state.trade.my_items.iter_mut().find(|(s, _)| *s == index) {
        previous.quantity += amount;
    } else {
        let mut offered = item.clone();
        offered.quantity = amount;
        state.trade.my_items.push((index, offered));
    }
    true
}

pub(crate) fn manual_editable(state: &GameState) -> bool {
    state.trade.can_edit()
        && state.trade.my_items.is_empty()
        && state.mod_config.auto_trade_task.is_none()
}

fn same_item(a: &crate::state::ItemEntry, b: &crate::state::ItemEntry) -> bool {
    a.template_id == b.template_id
        && a.options
            .iter()
            .map(|o| (o.option_id, o.param))
            .eq(b.options.iter().map(|o| (o.option_id, o.param)))
}

pub(crate) fn select_item(state: &mut GameState, slot: usize, quantity: i64) -> bool {
    let Ok(index) = i8::try_from(slot) else {
        return false;
    };
    if !manual_editable(state) {
        return false;
    }
    if quantity == 0 {
        state.trade.draft_items.retain(|(s, _)| *s != index);
        return true;
    }
    let Some(item) = state.player.inventory.get(slot).and_then(Option::as_ref) else {
        return false;
    };
    if !(1..=item.quantity).contains(&quantity) || !is_item_server_tradeable(item, state) {
        return false;
    }
    if let Some((_, draft)) = state
        .trade
        .draft_items
        .iter_mut()
        .find(|(s, _)| *s == index)
    {
        if !same_item(draft, item) {
            return false;
        }
        draft.quantity = quantity;
    } else {
        let mut draft = item.clone();
        draft.quantity = quantity;
        state.trade.draft_items.push((index, draft));
    }
    true
}

pub(crate) fn lock_manual(state: &mut GameState, net: &mut NetworkSession) -> bool {
    if !state.trade.can_edit() || state.mod_config.auto_trade_task.is_some() {
        return false;
    }
    if state.trade.my_gold > state.player.gold
        || state.trade.draft_items.iter().any(|(slot, draft)| {
            !state
                .player
                .inventory
                .get(*slot as usize)
                .and_then(Option::as_ref)
                .is_some_and(|item| {
                    same_item(item, draft)
                        && draft.quantity <= item.quantity
                        && is_item_server_tradeable(item, state)
                })
        })
    {
        state.push_info_toast("Hành trang đã thay đổi. Kiểm tra lại vàng và vật phẩm.".to_owned());
        return false;
    }
    // Move only successfully queued items. Retrying a full send queue cannot double a stack.
    while let Some((slot, draft)) = state.trade.draft_items.first() {
        if !offer_item(state, net, *slot as usize, draft.quantity) {
            return false;
        }
        state.trade.draft_items.remove(0);
    }
    lock(state, net)
}

pub(crate) fn lock(state: &mut GameState, net: &mut NetworkSession) -> bool {
    if state.trade.can_edit() {
        if !net.send(build_trade(5, -1, -1, 0)) {
            state.push_info_toast("Không gửi được yêu cầu khóa, hãy thử lại".to_owned());
            return false;
        }
        state.trade.my_locked = true;
    }
    state.trade.my_locked
}

pub(crate) fn confirm(state: &mut GameState, net: &mut NetworkSession) {
    if state.trade.can_confirm() {
        state.trade.my_confirmed = net.send(build_trade(7, -1, -1, 0));
        if !state.trade.my_confirmed {
            state.push_info_toast("Không gửi được xác nhận, hãy thử lại".to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        assets::AssetStore,
        clock::Instant,
        controller::dispatch_server_message,
        state::{ItemEntry, ItemOptionValue, ItemTemplate},
    };
    use nro_domain::PlayerId;
    use nro_services::{ClientRequest, TradeRequest};

    fn request(message: nro_protocol::Message) -> TradeRequest {
        let ClientRequest::Trade(request) =
            nro_services::decode_request_with_economy(message, true).unwrap()
        else {
            panic!("expected a trade request")
        };
        request
    }

    #[test]
    fn trade_invite_cannot_change_under_the_accept_button_and_waits_for_open() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let mut assets = AssetStore::discover(2);
        let (mut net, rx) = NetworkSession::local();
        for id in [20, 21] {
            dispatch_server_message(
                &mut state,
                &mut assets,
                &mut net,
                &nro_services::encode_trade_invite(PlayerId(id)),
            );
        }
        assert_eq!(state.active_panel, ActivePanel::None);
        assert_eq!(visible_invite(&state), Some(20));
        assert!(!state.trade.can_edit());
        accept_invite(&mut state, &mut net);
        assert_eq!(
            request(rx.try_recv().unwrap()),
            TradeRequest::AcceptInvite { player_id: 20 }
        );
        assert_eq!(state.active_panel, ActivePanel::None);
        assert!(state.trade.pending_invite_from.is_none());
        assert!(!lock(&mut state, &mut net));
        assert!(rx.try_recv().is_err());
        dispatch_server_message(
            &mut state,
            &mut assets,
            &mut net,
            &nro_services::encode_trade_open(PlayerId(20)),
        );
        assert!(state.trade.can_edit());
        crate::render::toggle_panel(&mut state, &mut net, ActivePanel::Inventory);
        assert_eq!(request(rx.try_recv().unwrap()), TradeRequest::Cancel);
        assert_eq!(state.active_panel, ActivePanel::Inventory);
        assert_eq!(state.trade.partner_id, None);
    }

    #[test]
    fn trade_deferred_expired_and_declined_invites_never_leave_a_blank_panel() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let (mut net, rx) = NetworkSession::local();
        state.active_panel = ActivePanel::NpcMenu;
        state.trade.pending_invite_from = Some(23);
        state.trade.invite_received_at = Some(Instant::now());
        poll_invite(&mut state);
        assert_eq!(state.active_panel, ActivePanel::NpcMenu);
        assert_eq!(visible_invite(&state), None);
        state.active_panel = ActivePanel::None;
        poll_invite(&mut state);
        assert_eq!(state.active_panel, ActivePanel::None);
        assert_eq!(visible_invite(&state), Some(23));
        state.trade.invite_received_at = Some(Instant::now() - INVITE_LIFETIME);
        poll_invite(&mut state);
        assert!(state.trade.pending_invite_from.is_none());
        assert_eq!(state.active_panel, ActivePanel::None);
        assert!(rx.try_recv().is_err());
        state.trade.pending_invite_from = Some(24);
        poll_invite(&mut state);
        cancel(&mut state, &mut net);
        assert_eq!(request(rx.try_recv().unwrap()), TradeRequest::Cancel);
        assert_eq!(state.active_panel, ActivePanel::None);
        assert!(state.trade.pending_invite_from.is_none());
    }

    #[test]
    fn trade_offers_respect_stock_balance_and_both_locks() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let (mut net, rx) = NetworkSession::local();
        state.trade.partner_id = Some(20);
        state.player.gold = 3_500_000_000;
        state.item_templates.insert(
            457,
            ItemTemplate {
                id: 457,
                item_type: 27,
                ..Default::default()
            },
        );
        state.player.inventory = vec![
            None,
            Some(ItemEntry {
                slot: 1,
                template_id: 457,
                quantity: 3,
                ..Default::default()
            }),
        ];
        state.player.inventory[1]
            .as_mut()
            .unwrap()
            .options
            .push(ItemOptionValue {
                option_id: 30,
                param: 1,
            });
        assert!(!offer_item(&mut state, &mut net, 1, 1));
        state.player.inventory[1].as_mut().unwrap().options.clear();
        assert!(!offer_gold(&mut state, &mut net, 3_500_000_001));
        assert!(offer_gold(&mut state, &mut net, 3_500_000_000));
        assert_eq!(
            request(rx.try_recv().unwrap()),
            TradeRequest::AddOffer {
                slot: -1,
                quantity: 3_500_000_000
            }
        );
        for amount in [1, 2] {
            assert!(offer_item(&mut state, &mut net, 1, amount));
            assert_eq!(
                request(rx.try_recv().unwrap()),
                TradeRequest::AddOffer {
                    slot: 1,
                    quantity: amount
                }
            );
        }
        assert_eq!(state.trade.offered(1), 3);
        assert_eq!(state.player.inventory[1].as_ref().unwrap().quantity, 3);
        assert!(!offer_item(&mut state, &mut net, 1, 1));
        confirm(&mut state, &mut net);
        assert!(lock(&mut state, &mut net));
        assert_eq!(request(rx.try_recv().unwrap()), TradeRequest::Lock);
        assert!(!offer_gold(&mut state, &mut net, 0));
        confirm(&mut state, &mut net);
        assert!(rx.try_recv().is_err());
        state.trade.partner_locked = true;
        confirm(&mut state, &mut net);
        confirm(&mut state, &mut net);
        assert_eq!(request(rx.try_recv().unwrap()), TradeRequest::Accept);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn trade_manual_edits_submit_only_the_final_quantity_and_reject_stale_inventory() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let (mut net, rx) = NetworkSession::local();
        state.trade.partner_id = Some(20);
        state.item_templates.insert(
            457,
            ItemTemplate {
                id: 457,
                item_type: 27,
                ..Default::default()
            },
        );
        state.player.inventory = vec![Some(ItemEntry {
            slot: 0,
            template_id: 457,
            quantity: 9,
            ..Default::default()
        })];
        assert!(select_item(&mut state, 0, 7));
        assert!(select_item(&mut state, 0, 0));
        assert!(state.trade.draft_items.is_empty());
        assert!(select_item(&mut state, 0, 6));
        assert!(select_item(&mut state, 0, 3));
        assert!(!select_item(&mut state, 0, 10));
        assert_eq!(state.trade.draft_items.len(), 1);
        assert_eq!(state.trade.draft_items[0].1.quantity, 3);
        state.player.inventory[0].as_mut().unwrap().quantity = 2;
        assert!(!lock_manual(&mut state, &mut net));
        state.player.inventory[0].as_mut().unwrap().quantity = 9;
        state.player.inventory[0]
            .as_mut()
            .unwrap()
            .options
            .push(ItemOptionValue {
                option_id: 47,
                param: 1,
            });
        assert!(!lock_manual(&mut state, &mut net));
        state.player.inventory[0].as_mut().unwrap().options.clear();
        assert!(!lock_manual(&mut state, &mut NetworkSession::new()));
        assert_eq!(state.trade.draft_items.len(), 1);
        assert!(rx.try_recv().is_err());
        assert!(lock_manual(&mut state, &mut net));
        assert_eq!(
            request(rx.try_recv().unwrap()),
            TradeRequest::AddOffer {
                slot: 0,
                quantity: 3
            }
        );
        assert_eq!(request(rx.try_recv().unwrap()), TradeRequest::Lock);
        assert_eq!(state.player.inventory[0].as_ref().unwrap().quantity, 9);
        assert_eq!(state.trade.offered(0), 3);
        assert!(state.trade.draft_items.is_empty());
        assert!(!select_item(&mut state, 0, 0));
        assert!(!lock_manual(&mut state, &mut net));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn trade_unsent_packets_do_not_advance_local_state() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let mut net = NetworkSession::new();
        state.trade.pending_invite_from = Some(31);
        accept_invite(&mut state, &mut net);
        assert_eq!(state.trade.pending_invite_from, Some(31));
        clear(&mut state);
        state.trade.partner_id = Some(31);
        state.player.gold = 100;
        assert!(!offer_gold(&mut state, &mut net, 50));
        assert_eq!(state.trade.my_gold, 0);
        assert!(!lock(&mut state, &mut net));
    }
}
