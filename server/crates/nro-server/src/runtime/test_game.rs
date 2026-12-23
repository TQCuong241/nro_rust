use super::{OpenNpcMenu, OpenNpcMenuContext, RuntimeHandler, SessionState, unix_time_millis};
use nro_domain::{PlayerSnapshot, ZoneId};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::test_game::{
    TEST_CADIC_BOX, TEST_GOKU_BOX, exchange_test_costume_box, open_test_costume_box,
};
use nro_services::{
    BagItemSelection, encode_item_bag_update, encode_npc_menu, encode_open_item_effect,
};

pub(super) const TEST_GAME_NPC_ID: i16 = 39;

impl RuntimeHandler {
    #[allow(dead_code)]
    pub(super) fn handle_open_test_game_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        if !self.test_game.enabled || player.hp <= 0 {
            return Self::notice("Chi mo cua hang test khi nhan vat con song");
        }
        let title = format!(
            "[SERVER TEST]\n{} thoi vang = 1 hop. Cai trang SSJ4 vinh vien voi 10 dong an cuc khung (SD, HP, KI, TNSM, De tu, Vang, Hut mau/KI, Chi mang, May man, Boss, Giap, Giam ST, Ne, Phan ST).\nVang map: 1.000-5.000 den 100.000-500.000 (20% roi).\n{}% roi 1-{} Xu Chill/con. Test: {}-{} ngoc, {}% roi {} thoi vang.",
            self.test_game.bars_per_box,
            self.chill_coin_drop_percent,
            nro_services::mob_farm::MAX_CHILL_COINS_PER_MOB,
            self.test_game.gems_min,
            self.test_game.gems_max,
            self.test_game.bar_chance_percent,
            self.test_game.bars_per_drop,
        );
        let message = match encode_npc_menu(
            nro_domain::NpcTemplateId(TEST_GAME_NPC_ID),
            &title,
            ["Doi hop\nGoku", "Doi hop\nCa Dic", "Cua\nhang", "Dong"],
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "test_game_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: nro_domain::NpcTemplateId(TEST_GAME_NPC_ID),
                    context: OpenNpcMenuContext::TestGame(player.id, player.zone_id),
                },
            );
        vec![message]
    }

    #[allow(dead_code)]
    pub(super) fn handle_test_game_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        opened_player_id: nro_domain::PlayerId,
        opened_zone_id: ZoneId,
        selection: usize,
    ) -> Vec<Message> {
        if selection == 3 {
            return Vec::new();
        }
        if selection == 2 {
            let pending = OpenNpcMenu {
                map: player.map_id,
                npc: nro_domain::NpcTemplateId(TEST_GAME_NPC_ID),
                context: OpenNpcMenuContext::Shop(9),
            };
            return self.handle_open_shop(session, player, pending, 9);
        }
        let box_template_id = match selection {
            0 => TEST_GOKU_BOX,
            1 => TEST_CADIC_BOX,
            _ => return Self::notice("Lua chon hop test khong hop le"),
        };
        if !self.test_game.enabled
            || opened_player_id != player.id
            || opened_zone_id != player.zone_id
        {
            return Self::notice("Menu test da het hieu luc, hay mo lai tai Santa");
        }
        let (snapshot, bag) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(owner) = sessions.current_owner_for_session(session.id) else {
                return Vec::new();
            };
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            if active.id != player.id
                || active.map_id != player.map_id
                || active.zone_id != opened_zone_id
                || active.hp <= 0
                || !owner.matches(active)
            {
                return Self::notice("Menu test da het hieu luc, hay mo lai tai Santa");
            }
            let catalog = self.catalog();
            let mut next = active.as_ref().clone();
            if let Err(error) = exchange_test_costume_box(
                &catalog,
                &mut next,
                self.test_game,
                box_template_id,
                unix_time_millis(),
            ) {
                return Self::notice(&error.to_string());
            }
            let bag = match encode_item_bag_update(&catalog, &next) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "test_game_exchange_bag", &error);
                }
            };
            active.replace_dirty(next.clone());
            (next, bag)
        };
        let name = if box_template_id == TEST_GOKU_BOX {
            "Hop Goku [TEST]"
        } else {
            "Hop Ca Dic [TEST]"
        };
        let mut responses = vec![bag];
        responses.extend(Self::notice(&format!(
            "Da doi {} thoi vang lay {name}. Dung hop trong hanh trang de mo.",
            self.test_game.bars_per_box
        )));
        responses.extend(self.personal_drop_update_messages(session, &snapshot));
        responses
    }

    pub(super) fn handle_test_costume_box_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (snapshot, bag, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(owner) = sessions.current_owner_for_session(session.id) else {
                return Vec::new();
            };
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            if active.hp <= 0 || !owner.matches(active) {
                return Vec::new();
            }
            let catalog = self.catalog();
            let mut next = active.as_ref().clone();
            let outcome = match open_test_costume_box(
                &catalog,
                &mut next,
                self.test_game,
                selection,
                unix_time_millis(),
                self.next_drop_entropy(),
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            let bag = match encode_item_bag_update(&catalog, &next) {
                Ok(message) => message,
                Err(error) => return Self::protocol_failure(session, "test_game_open_bag", &error),
            };
            active.replace_dirty(next.clone());
            (next, bag, outcome)
        };
        let reward_name = if outcome.consumed_template_id == TEST_CADIC_BOX {
            "Ca Dic SSJ4"
        } else {
            "Goku SSJ4"
        };
        let mut responses = vec![
            bag,
            encode_open_item_effect(outcome.source_icon_id, outcome.reward_icon_id),
        ];
        responses.extend(Self::notice(&format!(
            "Nhan cai trang {reward_name} vinh vien voi 10 dong an cuc khung da luu trong hanh trang!"
        )));
        responses.extend(self.personal_drop_update_messages(session, &snapshot));
        responses
    }
}
