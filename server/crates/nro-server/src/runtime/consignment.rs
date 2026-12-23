use super::{
    CONSIGNMENT_NPC_ID, ConsignmentMenu, OpenNpcMenu, OpenNpcMenuContext, RuntimeHandler,
    SessionState, unix_time_millis,
};
use crate::logging::{self, Level};
use nro_domain::{ItemStack, NpcTemplateId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_persistence::{ConsignmentRecord, ConsignmentRepository, PersistenceError};
use nro_protocol::Message;
use nro_services::{
    ConsignmentCurrency, ConsignmentError, ConsignmentListing, ConsignmentMarket,
    NewConsignmentListing, encode_consignment_page, encode_consignment_shop, encode_currency,
    encode_item_bag_update, encode_npc_menu,
};
use std::hash::{DefaultHasher, Hash, Hasher};

impl RuntimeHandler {
    pub(crate) fn handle_open_consignment_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let message = match encode_npc_menu(
            NpcTemplateId(CONSIGNMENT_NPC_ID),
            "Cửa hàng chúng tôi chuyên mua bán hàng hiệu, hàng độc. Cảm ơn bạn đã ghé thăm.",
            ["Hướng\ndẫn\nthêm", "Mua bán\nKý gửi", "Từ chối"],
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "consignment_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(CONSIGNMENT_NPC_ID),
                    context: OpenNpcMenuContext::Consignment(ConsignmentMenu::Base),
                },
            );
        vec![message]
    }

    pub(crate) fn handle_consignment_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        pending: OpenNpcMenu,
        menu: ConsignmentMenu,
        selection: usize,
    ) -> Vec<Message> {
        match (menu, selection) {
            (ConsignmentMenu::Base, 0) => Self::notice(
                "Phí đăng bán là 5 ngọc xanh, phí bán thành công là 5% (làm tròn xuống). Chọn giá vàng rồi chọn Vàng hoặc Thỏi vàng ở bảng xác nhận; hồng ngọc giữ nguyên. Giá thỏi vàng hiện ở cột giá vàng trên client cũ, khi mua sẽ có bảng xác nhận ghi rõ số thỏi. Thỏi vàng được trừ và nhận trực tiếp trong hành trang, không đổi thành vàng trong ví.",
            ),
            (ConsignmentMenu::Base, 1) => {
                if !self.session_account_active(session.id) {
                    return Self::notice("Bạn cần kích hoạt thành viên để sử dụng cửa hàng ký gửi");
                }
                self.handle_open_consignment_shop(session, player, pending)
            }
            (ConsignmentMenu::Base, 2) => Vec::new(),
            (
                ConsignmentMenu::ListCurrency {
                    slot,
                    price,
                    quantity,
                    item_fingerprint,
                },
                choice @ 0..=1,
            ) => {
                let reopened = self.handle_open_consignment_shop(session, player, pending);
                if !reopened.iter().any(|message| message.command == -44) {
                    return reopened;
                }
                self.post_consignment_list(
                    session,
                    slot,
                    if choice == 0 { 0 } else { 2 },
                    price,
                    quantity,
                    Some(item_fingerprint),
                )
            }
            (ConsignmentMenu::ListCurrency { .. }, 2) | (ConsignmentMenu::GoldBarBuy { .. }, 1) => {
                self.handle_open_consignment_shop(session, player, pending)
            }
            (
                ConsignmentMenu::GoldBarBuy {
                    listing_id,
                    price,
                    listed_at_ms,
                },
                0,
            ) => {
                let reopened = self.handle_open_consignment_shop(session, player, pending);
                if !reopened.iter().any(|message| message.command == -44) {
                    return reopened;
                }
                self.post_consignment_buy(session, listing_id, Some((price, listed_at_ms)))
            }
            (ConsignmentMenu::Shop, _) => {
                Self::notice("Hãy mở lại NPC ký gửi trước khi chọn mục này")
            }
            _ => Self::notice("Mục ký gửi đã chọn không hợp lệ"),
        }
    }

    pub(crate) fn handle_open_consignment_shop(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        pending: OpenNpcMenu,
    ) -> Vec<Message> {
        if pending.npc.0 != CONSIGNMENT_NPC_ID || pending.map != player.map_id {
            return Self::notice("Cửa hàng ký gửi không còn hợp lệ");
        }
        let market = self
            .consignment
            .lock()
            .expect("consignment market poisoned");
        let message = match encode_consignment_shop(
            &self.catalog(),
            &market,
            player,
            self.client_version(session.id),
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "consignment_shop", &error),
        };
        drop(market);
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(CONSIGNMENT_NPC_ID),
                    context: OpenNpcMenuContext::Consignment(ConsignmentMenu::Shop),
                },
            );
        vec![message]
    }

    pub(crate) fn consignment_is_open(&self, session_id: u64, player: &PlayerSnapshot) -> bool {
        if !self.session_account_active(session_id) {
            return false;
        }
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .get(&session_id)
            .is_some_and(|pending| {
                pending.map == player.map_id
                    && pending.npc.0 == CONSIGNMENT_NPC_ID
                    && pending.context == OpenNpcMenuContext::Consignment(ConsignmentMenu::Shop)
            })
    }

    pub(crate) fn handle_consignment_list(
        &self,
        session: SessionContext,
        slot: i16,
        money_type: i8,
        price: i64,
        quantity: i64,
    ) -> Vec<Message> {
        if money_type != 0 {
            return self.post_consignment_list(session, slot, money_type, price, quantity, None);
        }
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi ký gửi vật phẩm");
        };
        if !self.consignment_is_open(session.id, &player) {
            return Self::notice("Hãy mở cửa hàng ký gửi trước");
        }
        let Ok(slot_index) = usize::try_from(slot) else {
            return Self::notice("Ô vật phẩm ký gửi không hợp lệ");
        };
        if quantity > nro_services::consignment_quantity_limit(self.client_version(session.id)) {
            return Self::notice("Số lượng vượt giới hạn ký gửi của client hiện tại");
        }
        let Some(item) = player
            .inventory
            .iter()
            .find(|item| usize::from(item.slot) == slot_index)
        else {
            return Self::notice("Vật phẩm ký gửi không tồn tại");
        };
        let catalog = self.catalog();
        let Some(template) = catalog.items.get(&item.template_id) else {
            return Self::notice("Mẫu vật phẩm ký gửi không tồn tại");
        };
        let mut preview_market = self
            .consignment
            .lock()
            .expect("consignment market poisoned")
            .clone();
        let mut preview_player = player.as_ref().clone();
        if let Err(error) = preview_market.list_item(
            &mut preview_player,
            NewConsignmentListing {
                slot: slot_index,
                money_type,
                price,
                quantity,
                item_type: template.item_type,
                listed_at_ms: unix_time_millis(),
            },
        ) {
            return Self::consignment_error_notice(&error);
        }
        self.open_consignment_confirmation(
            session,
            &player,
            ConsignmentMenu::ListCurrency {
                slot,
                price,
                quantity,
                item_fingerprint: consignment_item_fingerprint(item),
            },
            &format!("Chọn loại tiền cho giá {price} của {} x{quantity}.\nThỏi vàng là vật phẩm trong hành trang, không phải vàng trong ví.", template.name),
            &["Vàng", "Thỏi vàng", "Hủy"],
        )
    }

    fn post_consignment_list(
        &self,
        session: SessionContext,
        slot: i16,
        money_type: i8,
        price: i64,
        quantity: i64,
        expected_item_fingerprint: Option<u64>,
    ) -> Vec<Message> {
        let Ok(slot) = usize::try_from(slot) else {
            return Self::notice("Ô vật phẩm ký gửi không hợp lệ");
        };
        let client_version = self.client_version(session.id);
        let now_ms = unix_time_millis();
        let messages = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi ký gửi vật phẩm");
            };
            if !self.consignment_is_open(session.id, player) {
                return Self::notice("Hãy mở cửa hàng ký gửi trước");
            }
            if client_version < 222
                && quantity > nro_services::consignment_quantity_limit(client_version)
            {
                return Self::notice(
                    "Client cũ chỉ hỗ trợ ký gửi tối đa 99 vật phẩm/lô. Cập nhật client 2.2.2 trở lên để ký gửi tối đa 9.999.",
                );
            }
            let catalog = self.catalog();
            if let Some(expected) = expected_item_fingerprint {
                let current = player
                    .inventory
                    .iter()
                    .find(|item| usize::from(item.slot) == slot);
                if current.is_none_or(|item| consignment_item_fingerprint(item) != expected) {
                    return Self::notice("Vật phẩm ký gửi đã thay đổi, vui lòng chọn lại");
                }
            }
            let item_type = player
                .inventory
                .iter()
                .find(|item| usize::from(item.slot) == slot)
                .and_then(|item| catalog.items.get(&item.template_id))
                .map(|template| template.item_type);
            let Some(item_type) = item_type else {
                return Self::notice("Vật phẩm ký gửi không tồn tại");
            };
            let mut market = self
                .consignment
                .lock()
                .expect("consignment market poisoned");
            let mut next_market = market.clone();
            let mut next_player = player.as_ref().clone();
            if let Err(error) = next_market.list_item(
                &mut next_player,
                NewConsignmentListing {
                    slot,
                    money_type,
                    price,
                    quantity,
                    item_type,
                    listed_at_ms: now_ms,
                },
            ) {
                return Self::consignment_error_notice(&error);
            }
            if let Err(error) = next_player.validate() {
                return Self::notice(&format!("Không thể đăng bán: {error}"));
            }
            let bag = match encode_item_bag_update(&self.catalog(), &next_player) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "consignment_list_bag", &error);
                }
            };
            let shop = match encode_consignment_shop(
                &self.catalog(),
                &next_market,
                &next_player,
                client_version,
            ) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "consignment_list_shop", &error);
                }
            };
            next_player.version =
                match self.persist_consignment_transaction(&next_player, &next_market) {
                    Ok(version) => version,
                    Err(error) => {
                        return Self::consignment_persistence_notice(session, "list", &error);
                    }
                };
            *market = next_market;
            **player = next_player.clone();
            vec![bag, shop, encode_currency(&next_player, client_version)]
        };
        let mut responses = messages;
        responses.extend(Self::notice("Đăng bán vật phẩm thành công"));
        responses
    }

    pub(crate) fn handle_consignment_buy(
        &self,
        session: SessionContext,
        listing_id: i16,
    ) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi mua vật phẩm ký gửi");
        };
        if !self.consignment_is_open(session.id, &player) {
            return Self::notice("Hãy mở cửa hàng ký gửi trước");
        }
        let mut preview_market = self
            .consignment
            .lock()
            .expect("consignment market poisoned")
            .clone();
        let Some(listing) = preview_market
            .listings()
            .iter()
            .find(|listing| listing.id == i32::from(listing_id))
            .cloned()
        else {
            return Self::consignment_error_notice(&ConsignmentError::ListingNotFound);
        };
        if listing.currency() != ConsignmentCurrency::GoldBar {
            return self.post_consignment_buy(session, listing_id, None);
        }
        let mut preview_player = player.as_ref().clone();
        if let Err(error) = preview_market.buy_item(&mut preview_player, listing.id) {
            return Self::consignment_error_notice(&error);
        }
        self.open_consignment_confirmation(
            session,
            &player,
            ConsignmentMenu::GoldBarBuy {
                listing_id,
                price: listing.price(),
                listed_at_ms: listing.listed_at_ms,
            },
            &format!("Giá món này là {} thỏi vàng.\nTrừ trực tiếp thỏi vàng trong hành trang, không trừ vàng trong ví.\nBạn có muốn mua không?", listing.price()),
            &["Đồng ý", "Từ chối"],
        )
    }

    fn open_consignment_confirmation(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: ConsignmentMenu,
        title: &str,
        options: &[&str],
    ) -> Vec<Message> {
        let message = match encode_npc_menu(
            NpcTemplateId(CONSIGNMENT_NPC_ID),
            title,
            options.iter().copied(),
        ) {
            Ok(message) => message,
            Err(error) => {
                return Self::protocol_failure(session, "consignment_confirmation", &error);
            }
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(CONSIGNMENT_NPC_ID),
                    context: OpenNpcMenuContext::Consignment(menu),
                },
            );
        vec![message]
    }

    fn post_consignment_buy(
        &self,
        session: SessionContext,
        listing_id: i16,
        expected_gold_bar_price: Option<(i64, u64)>,
    ) -> Vec<Message> {
        let client_version = self.client_version(session.id);
        let (item_name, messages) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi mua vật phẩm ký gửi");
            };
            if !self.consignment_is_open(session.id, player) {
                return Self::notice("Hãy mở cửa hàng ký gửi trước");
            }
            let mut market = self
                .consignment
                .lock()
                .expect("consignment market poisoned");
            if let Some(listing) = market
                .listings()
                .iter()
                .find(|listing| listing.id == i32::from(listing_id))
            {
                if listing.price() > i64::from(i32::MAX) && !self.client_wide_economy(session.id) {
                    return Self::notice(
                        "Can cap nhat client economy64 de mua vat pham co gia tren 2.147.483.647",
                    );
                }
                match (listing.currency(), expected_gold_bar_price) {
                    (ConsignmentCurrency::GoldBar, Some((price, listed_at_ms)))
                        if listing.price() == price && listing.listed_at_ms == listed_at_ms => {}
                    (ConsignmentCurrency::GoldBar, _) | (_, Some(_)) => {
                        return Self::notice("Giá ký gửi đã thay đổi, vui lòng mở lại vật phẩm");
                    }
                    _ => {}
                }
            }
            let mut next_market = market.clone();
            let mut next_player = player.as_ref().clone();
            let item_id = match next_market.buy_item(&mut next_player, i32::from(listing_id)) {
                Ok(item_id) => item_id,
                Err(error) => return Self::consignment_error_notice(&error),
            };
            let catalog = self.catalog();
            let Some(template) = catalog.items.get(&item_id) else {
                return Self::notice("Mẫu vật phẩm ký gửi không tồn tại");
            };
            if let Err(error) = next_player.validate() {
                return Self::notice(&format!("Không thể mua vật phẩm: {error}"));
            }
            let bag = match encode_item_bag_update(&self.catalog(), &next_player) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "consignment_buy_bag", &error);
                }
            };
            let shop = match encode_consignment_shop(
                &self.catalog(),
                &next_market,
                &next_player,
                client_version,
            ) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "consignment_buy_shop", &error);
                }
            };
            next_player.version =
                match self.persist_consignment_transaction(&next_player, &next_market) {
                    Ok(version) => version,
                    Err(error) => {
                        return Self::consignment_persistence_notice(session, "buy", &error);
                    }
                };
            *market = next_market;
            **player = next_player.clone();
            (
                template.name.clone(),
                vec![bag, shop, encode_currency(&next_player, client_version)],
            )
        };
        let mut responses = messages;
        responses.extend(Self::notice(&format!("Bạn đã nhận được {item_name}")));
        responses
    }

    pub(crate) fn handle_consignment_claim(
        &self,
        session: SessionContext,
        action: i8,
        listing_id: i16,
    ) -> Vec<Message> {
        match action {
            1 => self.handle_consignment_cancel(session, i32::from(listing_id)),
            2 => self.handle_consignment_money_claim(session, i32::from(listing_id)),
            _ => Self::notice("Thao tác ký gửi không hợp lệ"),
        }
    }

    pub(crate) fn handle_consignment_cancel(
        &self,
        session: SessionContext,
        listing_id: i32,
    ) -> Vec<Message> {
        let client_version = self.client_version(session.id);
        let messages = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi hủy ký gửi");
            };
            if !self.consignment_is_open(session.id, player) {
                return Self::notice("Hãy mở cửa hàng ký gửi trước");
            }
            let mut market = self
                .consignment
                .lock()
                .expect("consignment market poisoned");
            let mut next_market = market.clone();
            let mut next_player = player.as_ref().clone();
            if let Err(error) = next_market.cancel_item(&mut next_player, listing_id) {
                return Self::consignment_error_notice(&error);
            }
            if let Err(error) = next_player.validate() {
                return Self::notice(&format!("Không thể hủy ký gửi: {error}"));
            }
            let bag = match encode_item_bag_update(&self.catalog(), &next_player) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "consignment_cancel_bag", &error);
                }
            };
            let shop = match encode_consignment_shop(
                &self.catalog(),
                &next_market,
                &next_player,
                client_version,
            ) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "consignment_cancel_shop", &error);
                }
            };
            next_player.version =
                match self.persist_consignment_transaction(&next_player, &next_market) {
                    Ok(version) => version,
                    Err(error) => {
                        return Self::consignment_persistence_notice(session, "cancel", &error);
                    }
                };
            *market = next_market;
            **player = next_player.clone();
            vec![bag, shop, encode_currency(&next_player, client_version)]
        };
        let mut responses = messages;
        responses.extend(Self::notice("Hủy bán vật phẩm thành công"));
        responses
    }

    pub(crate) fn handle_consignment_money_claim(
        &self,
        session: SessionContext,
        listing_id: i32,
    ) -> Vec<Message> {
        let client_version = self.client_version(session.id);
        let (currency, amount, messages) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi nhận tiền ký gửi");
            };
            if !self.consignment_is_open(session.id, player) {
                return Self::notice("Hãy mở cửa hàng ký gửi trước");
            }
            let mut market = self
                .consignment
                .lock()
                .expect("consignment market poisoned");
            let mut next_market = market.clone();
            let mut next_player = player.as_ref().clone();
            let (currency, amount) = match next_market.claim_money(&mut next_player, listing_id) {
                Ok(outcome) => outcome,
                Err(error) => return Self::consignment_error_notice(&error),
            };
            if let Err(error) = next_player.validate() {
                return Self::notice(&format!("Không thể nhận tiền ký gửi: {error}"));
            }
            let shop = match encode_consignment_shop(
                &self.catalog(),
                &next_market,
                &next_player,
                client_version,
            ) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "consignment_claim_shop", &error);
                }
            };
            let mut messages = Vec::new();
            if currency == ConsignmentCurrency::GoldBar {
                match encode_item_bag_update(&self.catalog(), &next_player) {
                    Ok(bag) => messages.push(bag),
                    Err(error) => {
                        return Self::protocol_failure(session, "consignment_claim_bag", &error);
                    }
                }
            }
            messages.extend([shop, encode_currency(&next_player, client_version)]);
            next_player.version =
                match self.persist_consignment_transaction(&next_player, &next_market) {
                    Ok(version) => version,
                    Err(error) => {
                        return Self::consignment_persistence_notice(session, "claim", &error);
                    }
                };
            *market = next_market;
            **player = next_player.clone();
            (currency, amount, messages)
        };
        let currency = currency.label();
        let mut responses = messages;
        responses.extend(Self::notice(&format!(
            "Bán vật phẩm thành công, bạn nhận {amount} {currency}"
        )));
        responses
    }

    pub(crate) fn handle_consignment_page(
        &self,
        session: SessionContext,
        tab: i8,
        page: i8,
    ) -> Vec<Message> {
        let (Ok(tab), Ok(page)) = (u8::try_from(tab), u8::try_from(page)) else {
            return Self::notice("Trang ký gửi không hợp lệ");
        };
        let client_version = self.client_version(session.id);
        self.with_active_player(session.id, |player| {
            if !self.consignment_is_open(session.id, player) {
                return Self::notice("Hãy mở cửa hàng ký gửi trước");
            }
            let market = self
                .consignment
                .lock()
                .expect("consignment market poisoned");
            encode_consignment_page(&self.catalog(), &market, player, tab, page, client_version)
                .map_or_else(
                    |_| Self::notice("Trang ký gửi không hợp lệ"),
                    |message| vec![message],
                )
        })
        .unwrap_or_else(|| Self::notice("Bạn cần đăng nhập trước khi xem ký gửi"))
    }

    pub(crate) fn handle_consignment_bump(
        &self,
        session: SessionContext,
        listing_id: i16,
    ) -> Vec<Message> {
        let client_version = self.client_version(session.id);
        let messages = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi đưa vật phẩm lên đầu");
            };
            if !self.consignment_is_open(session.id, player) {
                return Self::notice("Hãy mở cửa hàng ký gửi trước");
            }
            let mut market = self
                .consignment
                .lock()
                .expect("consignment market poisoned");
            let mut next_market = market.clone();
            let mut next_player = player.as_ref().clone();
            if let Err(error) =
                next_market.bump_item(&mut next_player, i32::from(listing_id), unix_time_millis())
            {
                return Self::consignment_error_notice(&error);
            }
            let shop = match encode_consignment_shop(
                &self.catalog(),
                &next_market,
                &next_player,
                client_version,
            ) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "consignment_bump_shop", &error);
                }
            };
            next_player.version =
                match self.persist_consignment_transaction(&next_player, &next_market) {
                    Ok(version) => version,
                    Err(error) => {
                        return Self::consignment_persistence_notice(session, "bump", &error);
                    }
                };
            *market = next_market;
            **player = next_player.clone();
            vec![shop, encode_currency(&next_player, client_version)]
        };
        let mut responses = messages;
        responses.extend(Self::notice(
            "Đưa vật phẩm lên đầu thành công, đã trừ 5 triệu vàng",
        ));
        responses
    }

    pub(crate) fn persist_consignment_transaction(
        &self,
        player: &PlayerSnapshot,
        market: &ConsignmentMarket,
    ) -> Result<u64, PersistenceError> {
        let Some(repository) = &self.repository else {
            return Ok(player.version);
        };
        let records = market
            .listings()
            .iter()
            .map(consignment_record_from_listing)
            .collect::<Vec<_>>();
        repository.save_player_and_consignment(player, player.version, &records)
    }

    pub(crate) fn consignment_persistence_notice(
        session: SessionContext,
        operation: &str,
        error: &PersistenceError,
    ) -> Vec<Message> {
        logging::event(
            Level::Error,
            "persistence",
            "consignment_save_failed",
            &[
                ("session_id", session.id.to_string()),
                ("operation", operation.to_owned()),
                ("error", error.to_string()),
            ],
        );
        Self::notice("MariaDB chưa lưu được giao dịch ký gửi; không có thay đổi nào được áp dụng")
    }

    pub(crate) fn consignment_error_notice(error: &ConsignmentError) -> Vec<Message> {
        let text = match error {
            ConsignmentError::InvalidSlot => "Ô vật phẩm ký gửi không hợp lệ",
            ConsignmentError::InvalidTab | ConsignmentError::InvalidPage => {
                "Trang ký gửi không hợp lệ"
            }
            ConsignmentError::InvalidPrice => "Giá ký gửi phải lớn hơn 0",
            ConsignmentError::InvalidQuantity => "Số lượng ký gửi phải từ 1 đến 9.999",
            ConsignmentError::InvalidMoneyType => "Loại tiền ký gửi không hợp lệ",
            ConsignmentError::InvalidListing => "Dữ liệu vật phẩm ký gửi không hợp lệ",
            ConsignmentError::ItemNotEligible => "Vật phẩm này không thể ký gửi",
            ConsignmentError::InsufficientListingFee => {
                "Bạn cần ít nhất 5 ngọc xanh để trả phí đăng bán"
            }
            ConsignmentError::InsufficientFunds => "Bạn không đủ tiền để thực hiện",
            ConsignmentError::InsufficientGoldBars => "Bạn không đủ thỏi vàng trong hành trang",
            ConsignmentError::ListingNotFound => "Vật phẩm không tồn tại hoặc không còn được bán",
            ConsignmentError::NotOwner => "Vật phẩm không thuộc quyền sở hữu của bạn",
            ConsignmentError::AlreadySold => "Vật phẩm đã được bán",
            ConsignmentError::NotSold => "Vật phẩm chưa được bán",
            ConsignmentError::CannotBuyOwnListing => "Không thể mua vật phẩm do chính bạn đăng bán",
            ConsignmentError::InventoryFull => "Hành trang đã đầy",
            ConsignmentError::PowerRequired => {
                "Yêu cầu tài khoản đã kích hoạt và sức mạnh từ 17 tỷ"
            }
            ConsignmentError::BalanceLimit => "Số dư sau giao dịch vượt giới hạn",
            ConsignmentError::ArithmeticOverflow => "Giá trị giao dịch ký gửi quá lớn",
        };
        Self::notice(text)
    }
}

fn consignment_item_fingerprint(item: &ItemStack) -> u64 {
    let mut hasher = DefaultHasher::new();
    item.slot.hash(&mut hasher);
    item.template_id.0.hash(&mut hasher);
    item.quantity.hash(&mut hasher);
    item.created_at_ms.hash(&mut hasher);
    for option in &item.options {
        option.option_id.hash(&mut hasher);
        option.param.hash(&mut hasher);
    }
    hasher.finish()
}

pub(crate) fn consignment_listing_from_record(record: ConsignmentRecord) -> ConsignmentListing {
    ConsignmentListing {
        id: record.id,
        item_id: record.item_id,
        seller_id: record.player_id,
        tab: record.tab,
        gold_price: record.gold_price,
        ruby_price: record.ruby_price,
        quantity: record.quantity,
        listed_at_ms: record.listed_at_ms,
        options: record.options,
        sold: record.sold,
    }
}

pub(crate) fn consignment_record_from_listing(listing: &ConsignmentListing) -> ConsignmentRecord {
    ConsignmentRecord {
        id: listing.id,
        player_id: listing.seller_id,
        tab: listing.tab,
        item_id: listing.item_id,
        gold_price: listing.gold_price,
        ruby_price: listing.ruby_price,
        quantity: listing.quantity,
        options: listing.options.clone(),
        listed_at_ms: listing.listed_at_ms,
        sold: listing.sold,
    }
}
