use super::{
    OpenNpcMenu, OpenNpcMenuContext, RuntimeHandler, SessionPlayerOwner, SessionState,
    apply_live_shop_overrides, gender_code,
};
use nro_data::{GameCatalog, ShopTemplate};
use nro_domain::{Gender, MapId, PlayerSnapshot};
use nro_network::SessionContext;
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct OpenedShopSnapshot {
    pub(super) owner: SessionPlayerOwner,
    pub(super) map: MapId,
    pub(super) shop: ShopTemplate,
}

impl RuntimeHandler {
    pub(super) fn opened_shop_purchase_id(
        &self,
        session_id: u64,
        player: &PlayerSnapshot,
        opened: &OpenedShopSnapshot,
    ) -> Option<i16> {
        let pending = self
            .open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .get(&session_id)
            .copied()?;
        (pending.map == player.map_id
            && opened.map == player.map_id
            && pending.npc == opened.shop.npc_id
            && pending.context == OpenNpcMenuContext::Shop(opened.shop.id))
        .then_some(opened.shop.id)
    }

    pub(super) fn live_shop_template_for_tag(&self, tag: &str) -> Option<ShopTemplate> {
        let catalog = self.catalog();
        let shop = catalog
            .shops
            .values()
            .filter(|shop| shop.tag_name == tag)
            .min_by_key(|shop| shop.npc_id.0)?
            .clone();
        let overrides = self
            .live_ops
            .read()
            .shop_overrides
            .values()
            .filter(|value| value.shop_id == shop.id)
            .cloned()
            .collect::<Vec<_>>();
        Some(apply_live_shop_overrides(&catalog, shop, &overrides))
    }

    pub(super) fn capture_shop_open_player(
        &self,
        session: SessionContext,
        expected: &PlayerSnapshot,
    ) -> Option<(SessionPlayerOwner, PlayerSnapshot)> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        let owner = sessions.current_owner_for_session(session.id)?;
        let SessionState::Active(active) = sessions.get(&session.id)? else {
            return None;
        };
        if active.id != expected.id
            || active.account_id != expected.account_id
            || active.map_id != expected.map_id
            || active.zone_id != expected.zone_id
        {
            return None;
        }
        Some((owner, active.as_ref().clone()))
    }

    pub(super) fn record_opened_shop(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        pending: OpenNpcMenu,
        shop: ShopTemplate,
    ) -> bool {
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if sessions.current_owner_for_session(session.id).as_ref() != Some(owner) {
            return false;
        }
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            return false;
        };
        if active.map_id != pending.map
            || shop.npc_id != pending.npc
            || pending.context != OpenNpcMenuContext::Shop(shop.id)
        {
            return false;
        }
        active.opened_shop = Some(Arc::new(OpenedShopSnapshot {
            owner: owner.clone(),
            map: pending.map,
            shop,
        }));
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(session.id, pending);
        true
    }
}

pub(super) fn visible_shop_snapshot(
    catalog: &GameCatalog,
    shop: &ShopTemplate,
    gender: Gender,
    all_gender: bool,
) -> ShopTemplate {
    let mut visible = shop.clone();
    let gender = gender_code(gender);
    for tab in &mut visible.tabs {
        tab.offers.retain(|offer| {
            offer.is_sell
                && (all_gender
                    || catalog
                        .items
                        .get(&offer.item_id)
                        .is_some_and(|template| template.gender == gender || template.gender > 2))
        });
    }
    visible
}
