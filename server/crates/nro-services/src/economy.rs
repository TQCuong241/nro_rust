use crate::ServiceError;
use nro_domain::{
    Currency, Inventory, InventoryItem, ItemOption, ItemStack, PlayerSnapshot, ShopOffer, Wallet,
    buy_item, buy_item_with_item_payment, combine_items, sell_item, trade_items,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct EconomyService;

impl EconomyService {
    pub fn debit_currency(
        player: &mut PlayerSnapshot,
        currency: Currency,
        amount: i64,
    ) -> Result<(), ServiceError> {
        let mut wallet = wallet_from_player(player);
        wallet.debit(currency, amount)?;
        apply_wallet(player, &wallet);
        Ok(())
    }

    pub fn debit_item(
        player: &mut PlayerSnapshot,
        template_id: nro_domain::ItemTemplateId,
        quantity: i64,
    ) -> Result<(), ServiceError> {
        let mut inventory = inventory_from_player(player)?;
        let slot = inventory
            .items()
            .find_map(|(slot, item)| (item.template_id == template_id).then_some(slot))
            .ok_or(nro_domain::EconomyError::InsufficientQuantity)?;
        inventory.remove(slot, quantity)?;
        apply_inventory(player, &inventory)
    }

    pub fn deliver_item(
        player: &mut PlayerSnapshot,
        item: InventoryItem,
        stackable: bool,
        max_stack: i64,
    ) -> Result<usize, ServiceError> {
        player
            .validate_item_credit(item.template_id, item.quantity)
            .map_err(|_| ServiceError::InvalidState("item balance exceeds limit"))?;
        let mut inventory = inventory_from_player(player)?;
        let slot = inventory.add(item, stackable, max_stack)?;
        apply_inventory(player, &inventory)?;
        Ok(slot)
    }

    pub fn buy(
        player: &mut PlayerSnapshot,
        offer: &ShopOffer,
        quantity: i64,
    ) -> Result<usize, ServiceError> {
        let mut inventory = inventory_from_player(player)?;
        let mut wallet = wallet_from_player(player);
        let slot = buy_item(&mut inventory, &mut wallet, offer, quantity)?;
        apply_inventory(player, &inventory)?;
        apply_wallet(player, &wallet);
        Ok(slot)
    }

    pub fn sell(
        player: &mut PlayerSnapshot,
        slot: usize,
        quantity: i64,
        currency: Currency,
        unit_price: i64,
    ) -> Result<InventoryItem, ServiceError> {
        let mut inventory = inventory_from_player(player)?;
        let mut wallet = wallet_from_player(player);
        let sold = sell_item(
            &mut inventory,
            &mut wallet,
            slot,
            quantity,
            currency,
            unit_price,
        )?;
        apply_inventory(player, &inventory)?;
        apply_wallet(player, &wallet);
        Ok(sold)
    }

    pub fn buy_with_item_payment(
        player: &mut PlayerSnapshot,
        payment_template_id: nro_domain::ItemTemplateId,
        payment_quantity: i64,
        offer: &ShopOffer,
        quantity: i64,
    ) -> Result<usize, ServiceError> {
        let mut inventory = inventory_from_player(player)?;
        let slot = buy_item_with_item_payment(
            &mut inventory,
            payment_template_id,
            payment_quantity,
            offer,
            quantity,
        )?;
        apply_inventory(player, &inventory)?;
        Ok(slot)
    }

    pub fn trade(
        left: &mut PlayerSnapshot,
        left_slot: usize,
        left_quantity: i64,
        right: &mut PlayerSnapshot,
        right_slot: usize,
        right_quantity: i64,
        max_stack: i64,
    ) -> Result<(), ServiceError> {
        let mut left_inventory = inventory_from_player(left)?;
        let mut right_inventory = inventory_from_player(right)?;
        trade_items(
            &mut left_inventory,
            left_slot,
            left_quantity,
            &mut right_inventory,
            right_slot,
            right_quantity,
            max_stack,
        )?;
        let mut next_left = left.clone();
        let mut next_right = right.clone();
        apply_inventory(&mut next_left, &left_inventory)?;
        apply_inventory(&mut next_right, &right_inventory)?;
        *left = next_left;
        *right = next_right;
        Ok(())
    }

    pub fn combine(
        player: &mut PlayerSnapshot,
        ingredients: &[(usize, i64)],
        result: InventoryItem,
        stackable: bool,
        max_stack: i64,
    ) -> Result<usize, ServiceError> {
        let mut inventory = inventory_from_player(player)?;
        let slot = combine_items(&mut inventory, ingredients, result, stackable, max_stack)?;
        apply_inventory(player, &inventory)?;
        Ok(slot)
    }
}

fn inventory_from_player(player: &PlayerSnapshot) -> Result<Inventory, ServiceError> {
    let items = player.inventory.iter().map(|item| {
        (
            usize::from(item.slot),
            InventoryItem {
                template_id: item.template_id,
                quantity: item.quantity,
                options: item.options.clone(),
                created_at_ms: item.created_at_ms,
            },
        )
    });
    Ok(Inventory::from_indexed_items(
        player.inventory_capacity,
        items,
    )?)
}

fn apply_inventory(player: &mut PlayerSnapshot, inventory: &Inventory) -> Result<(), ServiceError> {
    let items = inventory
        .items()
        .map(|(slot, item)| {
            Ok(ItemStack {
                slot: u16::try_from(slot)
                    .map_err(|_| ServiceError::InvalidState("inventory slot exceeds u16"))?,
                template_id: item.template_id,
                quantity: item.quantity,
                options: item
                    .options
                    .iter()
                    .map(|option| ItemOption {
                        option_id: option.option_id,
                        param: option.param,
                    })
                    .collect(),
                created_at_ms: item.created_at_ms,
            })
        })
        .collect::<Result<Vec<_>, ServiceError>>()?;
    let coins = items
        .iter()
        .chain(&player.box_items)
        .chain(&player.equipment)
        .filter(|item| item.template_id == nro_domain::CHILL_COIN_TEMPLATE_ID)
        .try_fold(0_i64, |total, item| total.checked_add(item.quantity))
        .ok_or(nro_domain::EconomyError::ArithmeticOverflow)?;
    if !(0..=nro_domain::MAX_GAME_VALUE).contains(&coins) {
        return Err(ServiceError::InvalidState("item balance exceeds limit"));
    }
    player.inventory_slot_created_at_ms.fill(0);
    for item in &items {
        if let Some(created_at_ms) = player
            .inventory_slot_created_at_ms
            .get_mut(usize::from(item.slot))
        {
            *created_at_ms = item.created_at_ms;
        }
    }
    player.inventory = items;
    Ok(())
}

fn wallet_from_player(player: &PlayerSnapshot) -> Wallet {
    Wallet {
        gold: player.gold,
        gems: player.gems,
        ruby: player.ruby,
        coupon: player.coupon,
        event: player.event_currency,
    }
}

fn apply_wallet(player: &mut PlayerSnapshot, wallet: &Wallet) {
    player.gold = wallet.gold;
    player.gems = wallet.gems;
    player.ruby = wallet.ruby;
    player.coupon = wallet.coupon;
    player.event_currency = wallet.event;
}
