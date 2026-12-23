use crate::item_transfer::{ItemTransferError, add_item};
use nro_data::GameCatalog;
use nro_domain::{ItemOption, ItemStack, PlayerId, PlayerSnapshot, Wallet};
use nro_protocol::{Message, MessageWriter};
use std::{collections::HashSet, fmt};

pub const TRADE_MAX_QUANTITY: i64 = nro_domain::DEFAULT_ITEM_STACK_LIMIT;

fn trade_quantity_limit(template_id: nro_domain::ItemTemplateId) -> i64 {
    if template_id == nro_domain::CHILL_COIN_TEMPLATE_ID {
        nro_domain::MAX_GAME_VALUE
    } else {
        TRADE_MAX_QUANTITY
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TradeRequest {
    Invite { player_id: i32 },
    AcceptInvite { player_id: i32 },
    AddOffer { slot: i8, quantity: i64 },
    Cancel,
    Lock,
    Accept,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TradeOffer {
    pub gold: i64,
    pub items: Vec<TradeOfferedItem>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TradeOfferedItem {
    pub slot: u16,
    pub template_id: nro_domain::ItemTemplateId,
    pub quantity: i64,
    pub options: Vec<ItemOption>,
    pub created_at_ms: u64,
}

impl TradeOffer {
    pub fn add_item(&mut self, item: TradeOfferedItem) -> Result<(), TradeError> {
        if item.quantity <= 0 || item.quantity > trade_quantity_limit(item.template_id) {
            return Err(TradeError::QuantityLimit);
        }
        if let Some(existing) = self.items.iter_mut().find(|entry| entry.slot == item.slot) {
            if existing.template_id != item.template_id
                || existing.options != item.options
                || existing.created_at_ms != item.created_at_ms
            {
                return Err(TradeError::ItemChanged);
            }
            let quantity = existing
                .quantity
                .checked_add(item.quantity)
                .ok_or(TradeError::ArithmeticOverflow)?;
            if quantity > trade_quantity_limit(item.template_id) {
                return Err(TradeError::QuantityLimit);
            }
            existing.quantity = quantity;
        } else {
            if self.items.len() >= usize::from(u8::MAX) {
                return Err(TradeError::OfferTooLarge);
            }
            self.items.push(item);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TradeError {
    InvalidPlayer,
    InvalidSlot,
    InvalidQuantity,
    QuantityLimit,
    ItemChanged,
    ItemUnavailable,
    ItemNotTradeable,
    UnknownTemplate(i16),
    InvalidGold,
    InsufficientGold,
    GoldLimit,
    InventoryFull(PlayerId),
    OfferTooLarge,
    ArithmeticOverflow,
    InvalidState,
}

impl fmt::Display for TradeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPlayer => formatter.write_str("Người chơi giao dịch không hợp lệ"),
            Self::InvalidSlot => formatter.write_str("Ô vật phẩm giao dịch không hợp lệ"),
            Self::InvalidQuantity => formatter.write_str("Số lượng giao dịch không hợp lệ"),
            Self::QuantityLimit => formatter.write_str("Đã quá giới hạn giao dịch"),
            Self::ItemChanged => formatter.write_str("Vật phẩm giao dịch đã thay đổi"),
            Self::ItemUnavailable => {
                formatter.write_str("Vật phẩm giao dịch không còn đủ số lượng")
            }
            Self::ItemNotTradeable => formatter.write_str("Không thể giao dịch vật phẩm này"),
            Self::UnknownTemplate(_) => formatter.write_str("Không tìm thấy vật phẩm giao dịch"),
            Self::InvalidGold => formatter.write_str("Số vàng giao dịch không hợp lệ"),
            Self::InsufficientGold => formatter.write_str("Không đủ vàng để giao dịch"),
            Self::GoldLimit => formatter.write_str("Số vàng sau giao dịch vượt giới hạn tối đa"),
            Self::InventoryFull(_) => formatter.write_str("Không đủ chỗ trống trong hành trang"),
            Self::OfferTooLarge => formatter.write_str("Danh sách giao dịch quá lớn"),
            Self::ArithmeticOverflow => formatter.write_str("Giá trị giao dịch vượt giới hạn"),
            Self::InvalidState => formatter.write_str("Dữ liệu giao dịch không hợp lệ"),
        }
    }
}

impl std::error::Error for TradeError {}

pub fn prepare_trade_item(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    slot: usize,
    quantity: i64,
) -> Result<TradeOfferedItem, TradeError> {
    if quantity <= 0 {
        return Err(TradeError::InvalidQuantity);
    }
    let slot = u16::try_from(slot).map_err(|_| TradeError::InvalidSlot)?;
    let item = player
        .inventory
        .iter()
        .find(|item| item.slot == slot)
        .ok_or(TradeError::InvalidSlot)?;
    if quantity > trade_quantity_limit(item.template_id) {
        return Err(TradeError::QuantityLimit);
    }
    if item.quantity < quantity {
        return Err(TradeError::ItemUnavailable);
    }
    validate_tradeable(catalog, item)?;
    Ok(TradeOfferedItem {
        slot,
        template_id: item.template_id,
        quantity,
        options: item.options.clone(),
        created_at_ms: item.created_at_ms,
    })
}

pub fn validate_trade_offer(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    offer: &TradeOffer,
) -> Result<(), TradeError> {
    player.validate().map_err(|_| TradeError::InvalidState)?;
    if offer.gold < 0 || offer.gold > nro_domain::MAX_GAME_VALUE {
        return Err(TradeError::InvalidGold);
    }
    if player.gold < offer.gold {
        return Err(TradeError::InsufficientGold);
    }
    if offer.items.len() > usize::from(u8::MAX) {
        return Err(TradeError::OfferTooLarge);
    }

    let mut slots = HashSet::with_capacity(offer.items.len());
    for offered in &offer.items {
        if offered.quantity <= 0 || offered.quantity > trade_quantity_limit(offered.template_id) {
            return Err(TradeError::InvalidQuantity);
        }
        if !slots.insert(offered.slot) {
            return Err(TradeError::InvalidState);
        }
        let live = player
            .inventory
            .iter()
            .find(|item| item.slot == offered.slot)
            .ok_or(TradeError::ItemUnavailable)?;
        if live.template_id != offered.template_id
            || live.options != offered.options
            || live.created_at_ms != offered.created_at_ms
        {
            return Err(TradeError::ItemChanged);
        }
        if live.quantity < offered.quantity {
            return Err(TradeError::ItemUnavailable);
        }
        validate_tradeable(catalog, live)?;
    }
    Ok(())
}

pub fn execute_player_trade(
    catalog: &GameCatalog,
    left: &mut PlayerSnapshot,
    left_offer: &TradeOffer,
    right: &mut PlayerSnapshot,
    right_offer: &TradeOffer,
) -> Result<(), TradeError> {
    if left.id == right.id {
        return Err(TradeError::InvalidPlayer);
    }
    validate_trade_offer(catalog, left, left_offer)?;
    validate_trade_offer(catalog, right, right_offer)?;

    let mut next_left = left.clone();
    let mut next_right = right.clone();
    next_left.gold = exchanged_gold(left.gold, left_offer.gold, right_offer.gold)?;
    next_right.gold = exchanged_gold(right.gold, right_offer.gold, left_offer.gold)?;

    let left_items = offered_stacks(&next_left, left_offer)?;
    let right_items = offered_stacks(&next_right, right_offer)?;
    remove_offered_items(&mut next_left, left_offer)?;
    remove_offered_items(&mut next_right, right_offer)?;
    for item in right_items {
        add_received_item(catalog, &mut next_left, item)?;
    }
    for item in left_items {
        add_received_item(catalog, &mut next_right, item)?;
    }

    next_left.validate().map_err(|_| TradeError::InvalidState)?;
    next_right
        .validate()
        .map_err(|_| TradeError::InvalidState)?;
    *left = next_left;
    *right = next_right;
    Ok(())
}

#[must_use]
pub fn encode_trade_invite(inviter_id: PlayerId) -> Message {
    trade_player_message(0, inviter_id)
}

#[must_use]
pub fn encode_trade_open(counterparty_id: PlayerId) -> Message {
    trade_player_message(1, counterparty_id)
}

#[must_use]
pub fn encode_trade_remove(slot: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(2);
    writer.write_i8(slot);
    writer.into_message(-86)
}

#[must_use]
pub fn encode_trade_locked(offer: &TradeOffer) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(6);
    writer.write_economy_i64(offer.gold);
    writer.write_u8(u8::try_from(offer.items.len()).unwrap_or(u8::MAX));
    for item in &offer.items {
        writer.write_i16(item.template_id.0);
        writer.write_economy_i64(item.quantity);
        let options = crate::public_item_options_for_item(item.template_id, &item.options);
        writer.write_u8(u8::try_from(options.len()).unwrap_or(u8::MAX));
        for option in options.iter().take(usize::from(u8::MAX)) {
            writer.write_item_option_id(option.option_id);
            writer.write_i16(java_i16(option.param));
        }
    }
    writer.into_message(-86)
}

#[must_use]
pub fn encode_trade_close() -> Message {
    Message::new(-86, vec![7])
}

fn trade_player_message(action: u8, player_id: PlayerId) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(action);
    writer.write_i32(java_i32(player_id.0));
    writer.into_message(-86)
}

fn validate_tradeable(catalog: &GameCatalog, item: &ItemStack) -> Result<(), TradeError> {
    let template = catalog
        .items
        .get(&item.template_id)
        .ok_or(TradeError::UnknownTemplate(item.template_id.0))?;
    if item.options.iter().any(|option| option.option_id == 30)
        || matches!(item.template_id.0, 454 | 570 | 590 | 921)
        || matches!(
            template.item_type,
            5 | 6 | 7 | 8 | 11 | 13 | 22 | 23 | 24 | 28 | 31 | 32
        )
    {
        return Err(TradeError::ItemNotTradeable);
    }
    Ok(())
}

fn exchanged_gold(balance: i64, offered: i64, received: i64) -> Result<i64, TradeError> {
    let result = balance
        .checked_sub(offered)
        .and_then(|value| value.checked_add(received))
        .ok_or(TradeError::ArithmeticOverflow)?;
    if result < 0 {
        return Err(TradeError::InsufficientGold);
    }
    if result > Wallet::GOLD_LIMIT {
        return Err(TradeError::GoldLimit);
    }
    Ok(result)
}

fn offered_stacks(
    player: &PlayerSnapshot,
    offer: &TradeOffer,
) -> Result<Vec<ItemStack>, TradeError> {
    offer
        .items
        .iter()
        .map(|offered| {
            let mut item = player
                .inventory
                .iter()
                .find(|item| item.slot == offered.slot)
                .cloned()
                .ok_or(TradeError::ItemUnavailable)?;
            item.quantity = offered.quantity;
            Ok(item)
        })
        .collect()
}

fn remove_offered_items(player: &mut PlayerSnapshot, offer: &TradeOffer) -> Result<(), TradeError> {
    for offered in &offer.items {
        let index = player
            .inventory
            .iter()
            .position(|item| item.slot == offered.slot)
            .ok_or(TradeError::ItemUnavailable)?;
        if player.inventory[index].quantity < offered.quantity {
            return Err(TradeError::ItemUnavailable);
        }
        player.inventory[index].quantity -= offered.quantity;
        if player.inventory[index].quantity == 0 {
            player.inventory.remove(index);
            if let Some(created_at) = player
                .inventory_slot_created_at_ms
                .get_mut(usize::from(offered.slot))
            {
                *created_at = 0;
            }
        }
    }
    Ok(())
}

fn add_received_item(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    item: ItemStack,
) -> Result<(), TradeError> {
    add_item(
        catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        item,
    )
    .map_err(|err| match err {
        ItemTransferError::InventoryFull => TradeError::InventoryFull(player.id),
        _ => TradeError::InvalidState,
    })
}

fn java_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or_else(|_| {
        if value.is_negative() {
            i32::MIN
        } else {
            i32::MAX
        }
    })
}

fn java_i16(value: i32) -> i16 {
    i16::try_from(value).unwrap_or_else(|_| {
        if value.is_negative() {
            i16::MIN
        } else {
            i16::MAX
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::ItemTemplate;
    use nro_domain::{AccountId, Gender, ItemTemplateId};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        for (id, item_type, stackable) in [(194, 27, true), (12, 4, false), (64, 6, true)] {
            catalog.items.insert(
                ItemTemplateId(id),
                ItemTemplate {
                    id: ItemTemplateId(id),
                    name: format!("item-{id}"),
                    item_type,
                    gender: 3,
                    description: String::new(),
                    level: 0,
                    power_required: 0,
                    icon_id: 0,
                    part: -1,
                    is_up_to_up: stackable,
                    gold: 0,
                    gems: 0,
                    head: -1,
                    body: -1,
                    leg: -1,
                },
            );
        }
        catalog
    }

    fn player(account: i64, id_name: &str) -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(account),
                name: id_name.to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();

        let mut p = repository
            .load_by_account(AccountId(account))
            .unwrap()
            .unwrap();
        p.id = PlayerId(account);
        p
    }

    fn item(slot: u16, template_id: i16, quantity: i64) -> ItemStack {
        ItemStack {
            slot,
            template_id: ItemTemplateId(template_id),
            quantity,
            options: vec![ItemOption {
                option_id: 73,
                param: 0,
            }],
            created_at_ms: 10 + u64::from(slot),
        }
    }

    #[test]
    fn trade_accepts_full_9999_stacks_and_rejects_larger_offers() {
        let catalog = catalog();
        let mut left = player(11, "stackleft");
        let mut right = player(12, "stackright");
        left.inventory = vec![item(0, 194, 9_999)];
        right.inventory.clear();
        right.inventory_capacity = 1;
        right.inventory_slot_created_at_ms = vec![0];
        assert!(prepare_trade_item(&catalog, &left, 0, 10_000).is_err());
        let offer = TradeOffer {
            gold: 0,
            items: vec![prepare_trade_item(&catalog, &left, 0, 9_999).unwrap()],
        };
        execute_player_trade(
            &catalog,
            &mut left,
            &offer,
            &mut right,
            &TradeOffer::default(),
        )
        .unwrap();
        assert!(left.inventory.is_empty());
        assert_eq!(right.inventory.len(), 1);
        assert_eq!(right.inventory[0].quantity, 9_999);
    }

    #[test]
    fn trade_moves_gold_and_items_atomically() {
        let catalog = catalog();
        let mut left = player(1, "leftp");
        let mut right = player(2, "rightp");
        left.gold = 100;
        right.gold = 50;
        left.inventory = vec![item(0, 194, 5)];
        right.inventory = vec![item(0, 12, 1)];
        left.inventory_slot_created_at_ms[0] = 10;
        right.inventory_slot_created_at_ms[0] = 10;

        let left_offer = TradeOffer {
            gold: 20,
            items: vec![prepare_trade_item(&catalog, &left, 0, 3).unwrap()],
        };
        let right_offer = TradeOffer {
            gold: 5,
            items: vec![prepare_trade_item(&catalog, &right, 0, 1).unwrap()],
        };
        execute_player_trade(&catalog, &mut left, &left_offer, &mut right, &right_offer).unwrap();

        assert_eq!(left.gold, 85);
        assert_eq!(right.gold, 65);
        assert_eq!(
            left.inventory
                .iter()
                .find(|item| item.template_id.0 == 194)
                .unwrap()
                .quantity,
            2
        );
        assert!(left.inventory.iter().any(|item| item.template_id.0 == 12));
        assert_eq!(
            right
                .inventory
                .iter()
                .find(|item| item.template_id.0 == 194)
                .unwrap()
                .quantity,
            3
        );
        assert!(!right.inventory.iter().any(|item| item.template_id.0 == 12));
    }

    #[test]
    fn changed_item_or_full_inventory_rolls_back_both_players() {
        let catalog = catalog();
        let mut left = player(3, "left3");
        let mut right = player(4, "right4");
        left.inventory = vec![item(0, 194, 1)];
        left.inventory_slot_created_at_ms[0] = 10;
        let offer = TradeOffer {
            gold: 0,
            items: vec![prepare_trade_item(&catalog, &left, 0, 1).unwrap()],
        };
        left.inventory[0].template_id = ItemTemplateId(12);
        let before_left = left.clone();
        let before_right = right.clone();

        assert_eq!(
            execute_player_trade(
                &catalog,
                &mut left,
                &offer,
                &mut right,
                &TradeOffer::default()
            ),
            Err(TradeError::ItemChanged)
        );
        assert_eq!(left, before_left);
        assert_eq!(right, before_right);
    }

    #[test]
    fn beans_and_non_tradeable_options_are_rejected() {
        let catalog = catalog();
        let mut player = player(5, "blocked");
        player.inventory = vec![item(0, 64, 1), item(1, 12, 1)];
        player.inventory[1].options[0].option_id = 30;

        assert_eq!(
            prepare_trade_item(&catalog, &player, 0, 1),
            Err(TradeError::ItemNotTradeable)
        );
        assert_eq!(
            prepare_trade_item(&catalog, &player, 1, 1),
            Err(TradeError::ItemNotTradeable)
        );
    }

    #[test]
    fn trade_packets_match_the_legacy_action_shapes() {
        let invite = encode_trade_invite(PlayerId(42));
        assert_eq!(invite.command, -86);
        let mut reader = invite.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i32().unwrap(), 42);
        assert_eq!(reader.remaining(), 0);

        let open = encode_trade_open(PlayerId(84));
        let mut reader = open.reader();
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i32().unwrap(), 84);
        assert_eq!(reader.remaining(), 0);

        assert_eq!(encode_trade_remove(7), Message::new(-86, vec![2, 7]));
        assert_eq!(encode_trade_close(), Message::new(-86, vec![7]));

        let locked = encode_trade_locked(&TradeOffer {
            gold: 123,
            items: vec![TradeOfferedItem {
                slot: 3,
                template_id: ItemTemplateId(194),
                quantity: 2,
                options: vec![ItemOption {
                    option_id: 86,
                    param: 9,
                }],
                created_at_ms: 10,
            }],
        });
        let mut reader = locked.reader();
        assert_eq!(reader.read_u8().unwrap(), 6);
        assert_eq!(reader.read_i32().unwrap(), 123);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i16().unwrap(), 194);
        assert_eq!(reader.read_i32().unwrap(), 2);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 86);
        assert_eq!(reader.read_i16().unwrap(), 9);
        assert_eq!(reader.remaining(), 0);
    }
}
