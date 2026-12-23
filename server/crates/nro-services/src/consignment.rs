use nro_data::GameCatalog;
use nro_domain::{
    ItemOption, ItemStack, ItemTemplateId, PlayerId, PlayerSnapshot, Wallet,
    equipment_star_param_within_limit, is_equipment_star_option, options_equivalent,
};
use nro_protocol::{Message, MessageWriter, ProtocolError};
use std::{cmp::Reverse, fmt};

pub const CONSIGNMENT_COMMAND: i8 = -100;
pub const CONSIGNMENT_SHOP_COMMAND: i8 = -44;
pub const CONSIGNMENT_LISTING_FEE_GEMS: i64 = 5;
pub const CONSIGNMENT_MAX_QUANTITY: i64 = nro_domain::DEFAULT_ITEM_STACK_LIMIT;
pub const CONSIGNMENT_SELLER_FEE_PERCENT: i64 = 5;
pub const CONSIGNMENT_PAGE_SIZE: usize = 20;
pub const CONSIGNMENT_MIN_POWER: i64 = 17_000_000_000;
pub const CONSIGNMENT_BUMP_PRICE: i64 = 5_000_000;
pub const CONSIGNMENT_TAB_NAMES: [&str; 5] = ["Trang bị", "Phụ kiện", "Hỗ trợ", "Linh tinh", ""];
const GOLD_BAR_PRICE_MARKER: i64 = -2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsignmentCurrency {
    Gold,
    Ruby,
    GoldBar,
}

impl ConsignmentCurrency {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Gold => "vàng",
            Self::Ruby => "hồng ngọc",
            Self::GoldBar => "thỏi vàng",
        }
    }
}

pub const fn consignment_quantity_limit(client_version: u16) -> i64 {
    if client_version >= 222 {
        CONSIGNMENT_MAX_QUANTITY
    } else {
        99
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsignmentListing {
    pub id: i32,
    pub item_id: ItemTemplateId,
    pub seller_id: PlayerId,
    pub tab: u8,
    pub gold_price: i64,
    pub ruby_price: i64,
    pub quantity: i64,
    pub listed_at_ms: u64,
    pub options: Vec<ItemOption>,
    pub sold: bool,
}

impl ConsignmentListing {
    pub const fn currency(&self) -> ConsignmentCurrency {
        if self.gold_price > 0 {
            if self.ruby_price == GOLD_BAR_PRICE_MARKER {
                ConsignmentCurrency::GoldBar
            } else {
                ConsignmentCurrency::Gold
            }
        } else {
            ConsignmentCurrency::Ruby
        }
    }

    pub const fn price(&self) -> i64 {
        match self.currency() {
            ConsignmentCurrency::Gold | ConsignmentCurrency::GoldBar => self.gold_price,
            ConsignmentCurrency::Ruby => self.ruby_price,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NewConsignmentListing {
    pub slot: usize,
    pub money_type: i8,
    pub price: i64,
    pub quantity: i64,
    pub item_type: i8,
    pub listed_at_ms: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ConsignmentMarket {
    listings: Vec<ConsignmentListing>,
    next_id: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConsignmentError {
    InvalidSlot,
    InvalidTab,
    InvalidPage,
    InvalidPrice,
    InvalidQuantity,
    InvalidMoneyType,
    InvalidListing,
    ItemNotEligible,
    InsufficientListingFee,
    InsufficientFunds,
    InsufficientGoldBars,
    ListingNotFound,
    NotOwner,
    AlreadySold,
    NotSold,
    CannotBuyOwnListing,
    InventoryFull,
    PowerRequired,
    BalanceLimit,
    ArithmeticOverflow,
}

impl fmt::Display for ConsignmentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::InvalidSlot => "Ô hành trang ký gửi không hợp lệ",
            Self::InvalidTab => "Mục ký gửi không hợp lệ",
            Self::InvalidPage => "Trang ký gửi không hợp lệ",
            Self::InvalidPrice => "Giá ký gửi phải lớn hơn 0",
            Self::InvalidQuantity => "Số lượng ký gửi không hợp lệ",
            Self::InvalidMoneyType => "Loại tiền ký gửi không hợp lệ",
            Self::InvalidListing => "Dữ liệu vật phẩm ký gửi không hợp lệ",
            Self::ItemNotEligible => "Vật phẩm này không thể ký gửi",
            Self::InsufficientListingFee => "Bạn không đủ ngọc để trả phí ký gửi",
            Self::InsufficientFunds => "Bạn không đủ tiền",
            Self::InsufficientGoldBars => "Bạn không đủ thỏi vàng trong hành trang",
            Self::ListingNotFound => "Không tìm thấy vật phẩm ký gửi",
            Self::NotOwner => "Vật phẩm ký gửi này không phải của bạn",
            Self::AlreadySold => "Vật phẩm ký gửi đã được bán",
            Self::NotSold => "Vật phẩm ký gửi chưa được bán",
            Self::CannotBuyOwnListing => "Bạn không thể mua vật phẩm do chính mình ký gửi",
            Self::InventoryFull => "Hành trang đã đầy",
            Self::PowerRequired => "Bạn cần 17 tỷ sức mạnh để mua vật phẩm ký gửi",
            Self::BalanceLimit => "Tiền nhận từ ký gửi sẽ vượt giới hạn ví",
            Self::ArithmeticOverflow => "Giá trị giao dịch ký gửi vượt quá giới hạn cho phép",
        };
        formatter.write_str(text)
    }
}

impl std::error::Error for ConsignmentError {}

impl ConsignmentMarket {
    pub fn from_listings(listings: Vec<ConsignmentListing>) -> Result<Self, ConsignmentError> {
        let mut seen = std::collections::HashSet::with_capacity(listings.len());
        let mut max_id = 0;
        for listing in &listings {
            if listing.id <= 0
                || listing.id > i32::from(i16::MAX)
                || !seen.insert(listing.id)
                || listing.item_id.0 < 0
                || listing.seller_id.0 <= 0
                || listing.tab >= 4
                || listing.quantity <= 0
                || listing.quantity > CONSIGNMENT_MAX_QUANTITY
                || listing.price() > nro_domain::MAX_GAME_VALUE
                || (listing.gold_price <= 0) == (listing.ruby_price <= 0)
                || !listing
                    .options
                    .iter()
                    .all(equipment_star_param_within_limit)
            {
                return Err(ConsignmentError::InvalidListing);
            }
            max_id = max_id.max(listing.id);
        }
        let next_id = max_id
            .checked_add(1)
            .ok_or(ConsignmentError::ArithmeticOverflow)?;
        Ok(Self { listings, next_id })
    }

    #[must_use]
    pub fn listings(&self) -> &[ConsignmentListing] {
        &self.listings
    }

    #[must_use]
    pub fn active_count(&self, tab: u8) -> usize {
        self.sorted_active(tab).len()
    }

    #[must_use]
    pub fn own_count(&self, seller_id: PlayerId) -> usize {
        self.listings
            .iter()
            .filter(|listing| listing.seller_id == seller_id)
            .count()
    }

    pub fn list_item(
        &mut self,
        player: &mut PlayerSnapshot,
        listing: NewConsignmentListing,
    ) -> Result<i32, ConsignmentError> {
        let mut next_market = self.clone();
        let mut next_player = player.clone();
        let item_index = next_player
            .inventory
            .iter()
            .position(|item| usize::from(item.slot) == listing.slot)
            .ok_or(ConsignmentError::InvalidSlot)?;
        if !next_player.inventory[item_index]
            .options
            .iter()
            .all(equipment_star_param_within_limit)
        {
            return Err(ConsignmentError::InvalidListing);
        }
        if next_player.gems < CONSIGNMENT_LISTING_FEE_GEMS {
            return Err(ConsignmentError::InsufficientListingFee);
        }
        if listing.price <= 0 || listing.price > nro_domain::MAX_GAME_VALUE {
            return Err(ConsignmentError::InvalidPrice);
        }
        if !(1..=CONSIGNMENT_MAX_QUANTITY).contains(&listing.quantity)
            || listing.quantity > next_player.inventory[item_index].quantity
        {
            return Err(ConsignmentError::InvalidQuantity);
        }
        if !item_can_consign(&next_player.inventory[item_index], listing.item_type) {
            return Err(ConsignmentError::ItemNotEligible);
        }
        match next_player.inventory[item_index].template_id.0 {
            925..=931 if listing.money_type!=1 =>return Err(ConsignmentError::InvalidMoneyType),
            1464 if listing.money_type!=0 =>return Err(ConsignmentError::InvalidMoneyType),
            _=>{}
        }
        let (gold_price, ruby_price) = match listing.money_type {
            0 => (listing.price, -1),
            1 => (-1, listing.price),
            2 => (listing.price, GOLD_BAR_PRICE_MARKER),
            _ => return Err(ConsignmentError::InvalidMoneyType),
        };
        let item = next_player.inventory[item_index].clone();
        next_player.gems -= CONSIGNMENT_LISTING_FEE_GEMS;
        next_player.inventory[item_index].quantity -= listing.quantity;
        if next_player.inventory[item_index].quantity == 0 {
            next_player.inventory.remove(item_index);
            compact_inventory(&mut next_player);
        }
        let id = next_market.allocate_id()?;
        next_market.listings.push(ConsignmentListing {
            id,
            item_id: item.template_id,
            seller_id: next_player.id,
            tab: tab_for_item_type(listing.item_type),
            gold_price,
            ruby_price,
            quantity: listing.quantity,
            listed_at_ms: listing.listed_at_ms,
            options: item.options,
            sold: false,
        });
        *self = next_market;
        *player = next_player;
        Ok(id)
    }

    pub fn buy_item(
        &mut self,
        player: &mut PlayerSnapshot,
        listing_id: i32,
    ) -> Result<ItemTemplateId, ConsignmentError> {
        if player.power < CONSIGNMENT_MIN_POWER {
            return Err(ConsignmentError::PowerRequired);
        }
        let mut next_market = self.clone();
        let mut next_player = player.clone();
        let (item_id, quantity, options, currency, price, tab) = {
            let listing = next_market
                .listings
                .iter()
                .find(|listing| listing.id == listing_id)
                .ok_or(ConsignmentError::ListingNotFound)?;
            if listing.sold {
                return Err(ConsignmentError::AlreadySold);
            }
            if listing.seller_id == next_player.id {
                return Err(ConsignmentError::CannotBuyOwnListing);
            }
            if listing.price() <= 0 || listing.price() > nro_domain::MAX_GAME_VALUE {
                return Err(ConsignmentError::InvalidPrice);
            }
            (
                listing.item_id,
                listing.quantity,
                listing.options.clone(),
                listing.currency(),
                i64::from(listing.price()),
                listing.tab,
            )
        };
        match currency {
            ConsignmentCurrency::Gold => {
                if next_player.gold < price {
                    return Err(ConsignmentError::InsufficientFunds);
                }
                next_player.gold -= price;
            }
            ConsignmentCurrency::Ruby => {
                if next_player.ruby < price {
                    return Err(ConsignmentError::InsufficientFunds);
                }
                next_player.ruby -= price;
            }
            ConsignmentCurrency::GoldBar => spend_gold_bars(&mut next_player, price)?,
        }
        let deliver_stack = ItemStack {
            slot: 0,
            template_id: item_id,
            quantity,
            options,
            created_at_ms: unix_time_millis(),
        };
        let stackable = is_consign_stackable(&deliver_stack, tab);
        deliver_item(&mut next_player, deliver_stack, stackable)?;
        next_market
            .listings
            .iter_mut()
            .find(|listing| listing.id == listing_id)
            .expect("listing was validated before purchase")
            .sold = true;
        *self = next_market;
        *player = next_player;
        Ok(item_id)
    }

    pub fn cancel_item(
        &mut self,
        player: &mut PlayerSnapshot,
        listing_id: i32,
    ) -> Result<ItemTemplateId, ConsignmentError> {
        let mut next_market = self.clone();
        let mut next_player = player.clone();
        let index = next_market
            .listings
            .iter()
            .position(|listing| listing.id == listing_id)
            .ok_or(ConsignmentError::ListingNotFound)?;
        let listing = next_market.listings[index].clone();
        if listing.seller_id != next_player.id {
            return Err(ConsignmentError::NotOwner);
        }
        if listing.sold {
            return Err(ConsignmentError::AlreadySold);
        }
        let deliver_stack = ItemStack {
            slot: 0,
            template_id: listing.item_id,
            quantity: listing.quantity,
            options: listing.options,
            created_at_ms: unix_time_millis(),
        };
        let stackable = is_consign_stackable(&deliver_stack, listing.tab);
        deliver_item(&mut next_player, deliver_stack, stackable)?;
        next_market.listings.remove(index);
        *self = next_market;
        *player = next_player;
        Ok(listing.item_id)
    }

    pub fn claim_money(
        &mut self,
        player: &mut PlayerSnapshot,
        listing_id: i32,
    ) -> Result<(ConsignmentCurrency, i64), ConsignmentError> {
        let mut next_market = self.clone();
        let mut next_player = player.clone();
        let index = next_market
            .listings
            .iter()
            .position(|listing| listing.id == listing_id)
            .ok_or(ConsignmentError::ListingNotFound)?;
        let listing = next_market.listings[index].clone();
        if listing.seller_id != next_player.id {
            return Err(ConsignmentError::NotOwner);
        }
        if !listing.sold {
            return Err(ConsignmentError::NotSold);
        }
        let currency = listing.currency();
        let gross = i64::from(listing.price());
        if gross <= 0 {
            return Err(ConsignmentError::InvalidPrice);
        }
        let fee = gross
            .checked_mul(CONSIGNMENT_SELLER_FEE_PERCENT)
            .ok_or(ConsignmentError::ArithmeticOverflow)?
            / 100;
        let net = gross
            .checked_sub(fee)
            .ok_or(ConsignmentError::ArithmeticOverflow)?;
        if currency == ConsignmentCurrency::Gold {
            let next_balance = next_player
                .gold
                .checked_add(net)
                .ok_or(ConsignmentError::ArithmeticOverflow)?;
            if next_balance > Wallet::GOLD_LIMIT {
                return Err(ConsignmentError::BalanceLimit);
            }
            next_player.gold = next_balance;
        } else if currency == ConsignmentCurrency::Ruby {
            let next_balance = next_player
                .ruby
                .checked_add(net)
                .ok_or(ConsignmentError::ArithmeticOverflow)?;
            if next_balance > nro_domain::MAX_GAME_VALUE {
                return Err(ConsignmentError::BalanceLimit);
            }
            next_player.ruby = next_balance;
        } else {
            deliver_item(
                &mut next_player,
                ItemStack {
                    slot: 0,
                    template_id: ItemTemplateId(crate::item_use::GOLD_BAR_TEMPLATE_ID),
                    quantity: i64::try_from(net)
                        .map_err(|_| ConsignmentError::ArithmeticOverflow)?,
                    options: Vec::new(),
                    created_at_ms: unix_time_millis(),
                },
                true,
            )?;
        }
        next_market.listings.remove(index);
        *self = next_market;
        *player = next_player;
        Ok((currency, net))
    }

    pub fn bump_item(
        &mut self,
        player: &mut PlayerSnapshot,
        listing_id: i32,
        now_ms: u64,
    ) -> Result<(), ConsignmentError> {
        let mut next_market = self.clone();
        let mut next_player = player.clone();
        let listing = next_market
            .listings
            .iter_mut()
            .find(|listing| listing.id == listing_id)
            .ok_or(ConsignmentError::ListingNotFound)?;
        if listing.seller_id != next_player.id {
            return Err(ConsignmentError::NotOwner);
        }
        if listing.sold {
            return Err(ConsignmentError::AlreadySold);
        }
        if next_player.gold < CONSIGNMENT_BUMP_PRICE {
            return Err(ConsignmentError::InsufficientFunds);
        }
        next_player.gold -= CONSIGNMENT_BUMP_PRICE;
        listing.listed_at_ms = now_ms;
        *self = next_market;
        *player = next_player;
        Ok(())
    }

    fn allocate_id(&mut self) -> Result<i32, ConsignmentError> {
        let id = if self.next_id == 0 { 1 } else { self.next_id };
        if id > i32::from(i16::MAX) {
            return Err(ConsignmentError::ArithmeticOverflow);
        }
        self.next_id = id
            .checked_add(1)
            .ok_or(ConsignmentError::ArithmeticOverflow)?;
        Ok(id)
    }

    fn sorted_active(&self, tab: u8) -> Vec<&ConsignmentListing> {
        let mut items = self
            .listings
            .iter()
            .filter(|listing| listing.tab == tab && !listing.sold)
            .collect::<Vec<_>>();
        items.sort_by_key(|listing| Reverse((listing.listed_at_ms, listing.id)));
        items
    }
}

#[must_use]
pub fn item_can_consign(item: &ItemStack, item_type: i8) -> bool {
    if matches!(item.template_id.0,925..=931|1464|1166..=1169){
        return !item.options.iter().any(|o|o.option_id==30)
    }
    if item.template_id == nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID
        || item.template_id == nro_domain::costume_awakening::REFORGE_STONE_TEMPLATE_ID
        || item.template_id == nro_domain::costume_awakening::AWAKENING_STONE_TEMPLATE_ID
    {
        return !item.options.iter().any(|option| option.option_id == 30);
    }
    item.options
        .iter()
        .any(|option| matches!(option.option_id, 86 | 87))
        || matches!(item_type, 6 | 14 | 15)
        || (0..=20).contains(&item.template_id.0) && item.template_id.0 >= 14
}

#[must_use]
pub const fn tab_for_item_type(item_type: i8) -> u8 {
    match item_type {
        0..=2 => 0,
        3..=4 => 1,
        29 => 2,
        _ => 3,
    }
}

fn compact_inventory(player: &mut PlayerSnapshot) {
    player.inventory.sort_by_key(|item| item.slot);
    let mut created = vec![0; player.inventory_slot_created_at_ms.len()];
    for (slot, item) in player.inventory.iter_mut().enumerate() {
        item.slot = u16::try_from(slot).unwrap_or(u16::MAX);
        if let Some(value) = created.get_mut(slot) {
            *value = item.created_at_ms;
        }
    }
    player.inventory_slot_created_at_ms = created;
}

fn spend_gold_bars(player: &mut PlayerSnapshot, amount: i64) -> Result<(), ConsignmentError> {
    let is_spendable = |item: &ItemStack| {
        item.template_id == ItemTemplateId(crate::item_use::GOLD_BAR_TEMPLATE_ID)
            && !item.options.iter().any(|option| option.option_id == 30)
    };
    let available: i64 = player
        .inventory
        .iter()
        .filter(|item| is_spendable(item))
        .map(|item| i64::from(item.quantity))
        .sum();
    if available < amount {
        return Err(ConsignmentError::InsufficientGoldBars);
    }
    let mut remaining = amount;
    for item in player
        .inventory
        .iter_mut()
        .filter(|item| is_spendable(item))
    {
        let taken = remaining.min(i64::from(item.quantity));
        item.quantity -= taken;
        remaining -= taken;
        if remaining == 0 {
            break;
        }
    }
    player.inventory.retain(|item| item.quantity > 0);
    compact_inventory(player);
    Ok(())
}

fn is_consign_stackable(item: &ItemStack, tab: u8) -> bool {
    if tab < 2 {
        return false;
    }
    if item.options.iter().any(|opt| {
        is_equipment_star_option(opt.option_id)
            || matches!(
                opt.option_id,
                0..=5 | 22 | 23 | 27 | 28 | 47 | 49 | 50 | 77 | 97 | 100 | 101 | 103 | 107 | 108
            )
    }) {
        return false;
    }
    true
}

fn deliver_item(
    player: &mut PlayerSnapshot,
    mut item: ItemStack,
    stackable: bool,
) -> Result<usize, ConsignmentError> {
    player
        .validate_item_credit(item.template_id, item.quantity)
        .map_err(|_| ConsignmentError::BalanceLimit)?;
    if !item.options.iter().all(equipment_star_param_within_limit) {
        return Err(ConsignmentError::InvalidListing);
    }
    if item.options.is_empty() {
        item.options.push(ItemOption {
            option_id: 73,
            param: 0,
        });
    }
    let max_stack = nro_domain::item_stack_limit(item.template_id);
    let mut next_inventory = player.inventory.clone();
    let mut next_created_at = player.inventory_slot_created_at_ms.clone();
    let mut first_slot = None;
    if stackable {
        next_inventory.sort_by_key(|existing| existing.slot);
        for existing in next_inventory.iter_mut().filter(|existing| {
            existing.template_id == item.template_id
                && options_equivalent(&existing.options, &item.options)
        }) {
            if existing.quantity < max_stack {
                let available = max_stack - existing.quantity;
                let added = item.quantity.min(available);
                existing.quantity += added;
                item.quantity -= added;
                if first_slot.is_none() {
                    first_slot = Some(usize::from(existing.slot));
                }
                if item.quantity == 0 {
                    break;
                }
            }
        }
    }

    if item.quantity > 0 {
        let portion_size = if stackable { max_stack } else { 1 };
        let needed_slots = usize::try_from((item.quantity - 1) / portion_size + 1)
            .map_err(|_| ConsignmentError::ArithmeticOverflow)?;
        let empty_slots: Vec<usize> = (0..player.inventory_capacity)
            .filter(|slot| {
                let Ok(s) = u16::try_from(*slot) else {
                    return false;
                };
                next_inventory.iter().all(|existing| existing.slot != s)
            })
            .collect();
        if empty_slots.len() < needed_slots {
            return Err(ConsignmentError::InventoryFull);
        }
        for &slot in empty_slots.iter().take(needed_slots) {
            let to_add = item.quantity.min(portion_size);
            let mut delivered = item.clone();
            delivered.slot = u16::try_from(slot).map_err(|_| ConsignmentError::InventoryFull)?;
            delivered.quantity = to_add;
            next_inventory.push(delivered);
            if next_created_at.len() <= slot {
                next_created_at.resize(player.inventory_capacity.max(slot + 1), 0);
            }
            next_created_at[slot] = item.created_at_ms;
            if first_slot.is_none() {
                first_slot = Some(slot);
            }
            item.quantity -= to_add;
            if item.quantity == 0 {
                break;
            }
        }
    }
    next_inventory.sort_by_key(|entry| entry.slot);
    player.inventory = next_inventory;
    player.inventory_slot_created_at_ms = next_created_at;
    Ok(first_slot.unwrap_or(0))
}

fn unix_time_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

pub fn encode_consignment_page(
    catalog: &GameCatalog,
    market: &ConsignmentMarket,
    player: &PlayerSnapshot,
    tab: u8,
    page: u8,
    client_version: u16,
) -> Result<Message, ProtocolError> {
    if tab >= 4 {
        return Err(ProtocolError::InvalidFrame(
            "consignment market tab is invalid",
        ));
    }
    let items = visible_listings(market, tab, client_version);
    let max_page = page_count(items.len());
    if usize::from(page) >= max_page {
        return Err(ProtocolError::InvalidFrame(
            "consignment market page is invalid",
        ));
    }
    let start = usize::from(page) * CONSIGNMENT_PAGE_SIZE;
    let end = (start + CONSIGNMENT_PAGE_SIZE).min(items.len());
    let mut writer = MessageWriter::new();
    writer.write_u8(tab);
    writer.write_u8(
        u8::try_from(max_page)
            .map_err(|_| ProtocolError::InvalidFrame("too many consignment pages"))?,
    );
    writer.write_u8(page);
    writer.write_u8(
        u8::try_from(end - start)
            .map_err(|_| ProtocolError::InvalidFrame("too many consignment items"))?,
    );
    for listing in &items[start..end] {
        write_listing(&mut writer, catalog, listing, player, client_version, false)?;
    }
    Ok(writer.into_message(CONSIGNMENT_COMMAND))
}

pub fn encode_consignment_shop(
    catalog: &GameCatalog,
    market: &ConsignmentMarket,
    player: &PlayerSnapshot,
    client_version: u16,
) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(2);
    writer.write_u8(5);
    for (tab, tab_name) in CONSIGNMENT_TAB_NAMES.iter().enumerate() {
        writer.write_utf(tab_name)?;
        if tab == 4 {
            let entries = own_entries(catalog, market, player, client_version);
            writer.write_u8(0);
            writer.write_u8(
                u8::try_from(entries.len())
                    .map_err(|_| ProtocolError::InvalidFrame("too many own consignment items"))?,
            );
            for entry in entries {
                write_entry(&mut writer, catalog, &entry, player, client_version)?;
            }
        } else {
            let items = visible_listings(
                market,
                u8::try_from(tab).expect("tab fits u8"),
                client_version,
            );
            let page_count = page_count(items.len());
            let count = items.len().min(CONSIGNMENT_PAGE_SIZE);
            writer.write_u8(
                u8::try_from(page_count)
                    .map_err(|_| ProtocolError::InvalidFrame("too many consignment pages"))?,
            );
            writer.write_u8(
                u8::try_from(count)
                    .map_err(|_| ProtocolError::InvalidFrame("too many consignment items"))?,
            );
            for listing in items.into_iter().take(CONSIGNMENT_PAGE_SIZE) {
                write_listing(&mut writer, catalog, listing, player, client_version, false)?;
            }
        }
    }
    Ok(writer.into_message(CONSIGNMENT_SHOP_COMMAND))
}

#[derive(Clone, Debug)]
struct ViewEntry {
    item_id: ItemTemplateId,
    listing_id: i32,
    gold_price: i64,
    ruby_price: i64,
    buy_type: u8,
    quantity: i64,
    seller_id: PlayerId,
    options: Vec<ItemOption>,
}

fn visible_listings(
    market: &ConsignmentMarket,
    tab: u8,
    client_version: u16,
) -> Vec<&ConsignmentListing> {
    market
        .sorted_active(tab)
        .into_iter()
        .filter(|listing| listing.quantity <= consignment_quantity_limit(client_version))
        .collect()
}

fn own_entries(
    catalog: &GameCatalog,
    market: &ConsignmentMarket,
    player: &PlayerSnapshot,
    client_version: u16,
) -> Vec<ViewEntry> {
    let mut entries = market
        .listings
        .iter()
        .filter(|listing| {
            listing.seller_id == player.id
                && listing.quantity <= consignment_quantity_limit(client_version)
        })
        .map(|listing| ViewEntry {
            item_id: listing.item_id,
            listing_id: listing.id,
            gold_price: listing.gold_price,
            ruby_price: listing.ruby_price,
            buy_type: u8::from(listing.sold) + 1,
            quantity: listing.quantity,
            seller_id: listing.seller_id,
            options: listing.options.clone(),
        })
        .collect::<Vec<_>>();
    for item in &player.inventory {
        let Some(template) = catalog.items.get(&item.template_id) else {
            continue;
        };
        if item_can_consign(item, template.item_type) {
            entries.push(ViewEntry {
                item_id: item.template_id,
                listing_id: i32::from(item.slot),
                gold_price: -1,
                ruby_price: -1,
                buy_type: 0,
                quantity: item
                    .quantity
                    .min(consignment_quantity_limit(client_version)),
                seller_id: player.id,
                options: item.options.clone(),
            });
        }
    }
    entries
}

fn write_listing(
    writer: &mut MessageWriter,
    catalog: &GameCatalog,
    listing: &ConsignmentListing,
    player: &PlayerSnapshot,
    client_version: u16,
    own_panel: bool,
) -> Result<(), ProtocolError> {
    let entry = ViewEntry {
        item_id: listing.item_id,
        listing_id: listing.id,
        gold_price: listing.gold_price,
        ruby_price: listing.ruby_price,
        buy_type: if own_panel {
            u8::from(listing.sold) + 1
        } else {
            0
        },
        quantity: listing.quantity,
        seller_id: listing.seller_id,
        options: listing.options.clone(),
    };
    write_entry(writer, catalog, &entry, player, client_version)
}

fn write_entry(
    writer: &mut MessageWriter,
    catalog: &GameCatalog,
    entry: &ViewEntry,
    player: &PlayerSnapshot,
    client_version: u16,
) -> Result<(), ProtocolError> {
    if !catalog.items.contains_key(&entry.item_id) {
        return Err(ProtocolError::InvalidFrame(
            "consignment item template is missing",
        ));
    }
    writer.write_i16(entry.item_id.0);
    writer.write_i16(
        i16::try_from(entry.listing_id)
            .map_err(|_| ProtocolError::InvalidFrame("consignment listing id exceeds short"))?,
    );
    writer.write_economy_i64(entry.gold_price);
    writer.write_economy_i64(
        if entry.gold_price > 0 && entry.ruby_price == GOLD_BAR_PRICE_MARKER {
            -1
        } else {
            entry.ruby_price
        },
    );
    writer.write_u8(entry.buy_type);
    if client_version >= 222 {
        writer.write_i32(
            i32::try_from(entry.quantity)
                .map_err(|_| ProtocolError::InvalidFrame("consignment quantity exceeds int"))?,
        );
    } else {
        writer.write_i8(i8::try_from(entry.quantity).map_err(|_| {
            ProtocolError::InvalidFrame("consignment quantity exceeds legacy byte")
        })?);
    }
    writer.write_u8(u8::from(entry.seller_id == player.id));
    let mut options = crate::public_item_options_for_item(entry.item_id, &entry.options);
    if options.is_empty() {
        options.push(ItemOption {
            option_id: 73,
            param: 0,
        });
    }
    if catalog
        .items
        .get(&entry.item_id)
        .is_some_and(|item| item.item_type == 5)
    {
        crate::test_game::sort_costume_options(&mut options);
    }
    writer.write_u8(
        u8::try_from(options.len())
            .map_err(|_| ProtocolError::InvalidFrame("too many consignment options"))?,
    );
    for option in &options {
        writer.write_item_option_id(option.option_id);
        writer.write_i16(
            i16::try_from(option.param).map_err(|_| {
                ProtocolError::InvalidFrame("consignment option param exceeds short")
            })?,
        );
    }
    writer.write_u8(0);
    writer.write_u8(0);
    Ok(())
}

fn page_count(item_count: usize) -> usize {
    item_count.max(1).div_ceil(CONSIGNMENT_PAGE_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("consignment_gold_bar_tests.rs");
    use nro_data::ItemTemplate;
    use nro_domain::{
        AccountId, CharmState, Gender, IntrinsicState, ItemTimeState, MagicTreeState,
        MainTaskProgress, MapId, Position, ZoneId,
    };

    fn player(id: i64) -> PlayerSnapshot {
        PlayerSnapshot {
            id: PlayerId(id),
            account_id: AccountId(id),
            clan_id: None,
            name: format!("p{id}"),
            gender: Gender::Earth,
            head: 1,
            has_tennis_spaceship: false,
            account_protection_enabled: false,
            rebirth_count: 0,
            magic_tree: MagicTreeState::default(),
            charms: CharmState::default(),
            fusion_points: nro_domain::FusionPointBonuses::default(),
            intrinsic: IntrinsicState::default(),
            item_time: ItemTimeState::default(),
            map_id: MapId(1),
            zone_id: ZoneId(0),
            position: Position::default(),
            hp: 100,
            max_hp: 100,
            mp: 100,
            max_mp: 100,
            limit_power: 0,
            power: CONSIGNMENT_MIN_POWER,
            potential: 0,
            stamina: 100,
            max_stamina: 100,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 1,
            base_critical: 1,
            point_state: nro_domain::PointCalculationState::default(),
            activity_points: 0,
            gold: 100_000_000,
            gems: 20,
            ruby: 100,
            coupon: 0,
            event_currency: 0,
            event_points: nro_domain::EventPointState::default(),
            black_ball_rewards: nro_domain::BlackBallRewardState::default(),
            used_gift_codes: Vec::new(),
            radar_cards: Vec::new(),
            friends: Vec::new(),
            enemies: Vec::new(),
            equipment: Vec::new(),
            equipment_capacity: 13,
            equipment_slot_created_at_ms: vec![0; 13],
            inventory: vec![ItemStack {
                slot: 0,
                template_id: ItemTemplateId(100),
                quantity: 3,
                options: vec![ItemOption {
                    option_id: 86,
                    param: 1,
                }],
                created_at_ms: 10,
            }],
            inventory_capacity: 5,
            inventory_slot_created_at_ms: vec![10, 0, 0, 0, 0],
            box_items: Vec::new(),
            box_capacity: 20,
            box_slot_created_at_ms: vec![0; 20],
            main_task: MainTaskProgress::default(),
            mabu_egg: None,
            pet: None,
            skills: Vec::new(),
            skill_shortcuts: [-1; 10],
            selected_skill: None,
            version: 0,
        }
    }

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        catalog.items.insert(
            ItemTemplateId(100),
            ItemTemplate {
                id: ItemTemplateId(100),
                name: "eligible".to_owned(),
                item_type: 6,
                gender: 3,
                description: String::new(),
                level: 1,
                power_required: 0,
                icon_id: 1,
                part: 0,
                is_up_to_up: true,
                gold: 0,
                gems: 0,
                head: -1,
                body: -1,
                leg: -1,
            },
        );
        catalog
    }

    const fn listing(
        slot: usize,
        money_type: i8,
        price: i64,
        quantity: i64,
    ) -> NewConsignmentListing {
        NewConsignmentListing {
            slot,
            money_type,
            price,
            quantity,
            item_type: 6,
            listed_at_ms: 100,
        }
    }

    #[test]
    fn consignment_accepts_9999_and_preserves_legacy_wire_compatibility() {
        let mut market = ConsignmentMarket::default();
        let mut seller = player(1);
        seller.inventory[0].quantity = 9_999;
        let before = seller.clone();
        assert!(
            market
                .list_item(&mut seller, listing(0, 0, 100, 10_000))
                .is_err()
        );
        assert_eq!(seller, before);
        assert_eq!(
            own_entries(&catalog(), &market, &seller, 210)[0].quantity,
            99
        );
        assert!(encode_consignment_shop(&catalog(), &market, &seller, 210).is_ok());
        let id = market
            .list_item(&mut seller, listing(0, 0, 100, 9_999))
            .unwrap();
        let mut market = ConsignmentMarket::from_listings(market.listings().to_vec()).unwrap();
        let modern = encode_consignment_page(&catalog(), &market, &seller, 3, 0, 222).unwrap();
        let mut reader = modern.reader();
        assert_eq!(reader.read_u8().unwrap(), 3);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        reader.read_i32().unwrap();
        reader.read_i32().unwrap();
        reader.read_u8().unwrap();
        assert_eq!(reader.read_i32().unwrap(), 9_999);
        let legacy = encode_consignment_page(&catalog(), &market, &seller, 3, 0, 210).unwrap();
        let mut reader = legacy.reader();
        for expected in [3, 1, 0, 0] {
            assert_eq!(reader.read_u8().unwrap(), expected);
        }
        assert_eq!(reader.remaining(), 0);
        assert!(encode_consignment_shop(&catalog(), &market, &seller, 210).is_ok());
        let mut buyer = player(2);
        buyer.inventory.clear();
        market.buy_item(&mut buyer, id).unwrap();
        assert_eq!(buyer.inventory.len(), 1);
        assert_eq!(buyer.inventory[0].quantity, 9_999);
    }

    #[test]
    fn list_and_cancel_are_atomic_and_restore_item() {
        let mut market = ConsignmentMarket::default();
        let mut player = player(1);
        let id = market
            .list_item(&mut player, listing(0, 0, 50_000, 2))
            .unwrap();
        assert_eq!(id, 1);
        assert_eq!(player.gems, 15);
        assert_eq!(player.inventory[0].quantity, 1);
        market.cancel_item(&mut player, id).unwrap();
        assert_eq!(player.inventory[0].quantity, 3);
        assert!(market.listings().is_empty());
    }

    #[test]
    fn buy_claim_and_fee_follow_java_order() {
        let mut market = ConsignmentMarket::default();
        let mut seller = player(1);
        let mut buyer = player(2);
        let id = market
            .list_item(&mut seller, listing(0, 0, 100, 1))
            .unwrap();
        let before = buyer.gold;
        market.buy_item(&mut buyer, id).unwrap();
        assert_eq!(buyer.gold, before - 100);
        assert!(market.listings()[0].sold);
        market.claim_money(&mut seller, id).unwrap();
        assert_eq!(seller.gold, 100_000_095);
        assert!(market.listings().is_empty());
    }

    #[test]
    fn failed_buy_does_not_mark_listing_or_debit_wallet() {
        let mut market = ConsignmentMarket::default();
        let mut seller = player(1);
        let mut buyer = player(2);
        let id = market
            .list_item(&mut seller, listing(0, 0, 2_000_000_000, 1))
            .unwrap();
        buyer.gold = 0;
        let result = market.buy_item(&mut buyer, id);
        assert_eq!(result, Err(ConsignmentError::InsufficientFunds));
        assert_eq!(buyer.gold, 0);
        assert!(!market.listings()[0].sold);
    }

    #[test]
    fn packet_shapes_match_java_v231() {
        let mut market = ConsignmentMarket::default();
        let mut seller = player(1);
        market
            .list_item(&mut seller, listing(0, 0, 50_000, 2))
            .unwrap();
        let message = encode_consignment_page(&catalog(), &market, &seller, 3, 0, 231).unwrap();
        assert_eq!(message.command, -100);
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 3);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i16().unwrap(), 100);
        assert_eq!(reader.read_i16().unwrap(), 1);
        assert_eq!(reader.read_i32().unwrap(), 50_000);
        assert_eq!(reader.read_i32().unwrap(), -1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i32().unwrap(), 2);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i8().unwrap(), 86);
        assert_eq!(reader.read_i16().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn persisted_listings_restore_next_wire_id_and_reject_duplicates() {
        let persisted = ConsignmentListing {
            id: 7,
            item_id: ItemTemplateId(100),
            seller_id: PlayerId(1),
            tab: 3,
            gold_price: 10,
            ruby_price: -1,
            quantity: 1,
            listed_at_ms: 50,
            options: Vec::new(),
            sold: false,
        };
        let mut market = ConsignmentMarket::from_listings(vec![persisted.clone()]).unwrap();
        let mut seller = player(2);
        assert_eq!(
            market
                .list_item(&mut seller, listing(0, 0, 50_000, 1))
                .unwrap(),
            8
        );
        assert_eq!(
            ConsignmentMarket::from_listings(vec![persisted.clone(), persisted]),
            Err(ConsignmentError::InvalidListing)
        );
    }

    #[test]
    fn consignment_costume_options_use_hp_ki_attack_order_without_changing_listings() {
        let mut catalog = catalog();
        catalog
            .items
            .get_mut(&ItemTemplateId(100))
            .unwrap()
            .item_type = 5;
        let entry = ViewEntry {
            item_id: ItemTemplateId(100),
            listing_id: 1,
            gold_price: 10,
            ruby_price: -1,
            buy_type: 0,
            quantity: 1,
            seller_id: PlayerId(2),
            options: [97, 103, 77, 50]
                .into_iter()
                .map(|option_id| ItemOption {
                    option_id,
                    param: 10,
                })
                .collect(),
        };
        let mut writer = MessageWriter::new();
        write_entry(&mut writer, &catalog, &entry, &player(1), 231).unwrap();
        let message = writer.into_message(-44);
        let mut reader = message.reader();
        assert_eq!(reader.read_i16().unwrap(), 100);
        assert_eq!(reader.read_i16().unwrap(), 1);
        let _gold = reader.read_i32().unwrap();
        let _ruby = reader.read_i32().unwrap();
        let _buy_type = reader.read_u8().unwrap();
        let _quantity = reader.read_i32().unwrap();
        let _is_owner = reader.read_u8().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 4);
        for expected in [77, 103, 50, 97] {
            assert_eq!(reader.read_u8().unwrap(), expected);
            assert_eq!(reader.read_i16().unwrap(), 10);
        }
        assert_eq!(entry.options[0].option_id, 97);
    }

    #[test]
    fn packet_adds_java_default_option_for_empty_listing_options() {
        let market = ConsignmentMarket::from_listings(vec![ConsignmentListing {
            id: 1,
            item_id: ItemTemplateId(100),
            seller_id: PlayerId(2),
            tab: 3,
            gold_price: 10,
            ruby_price: -1,
            quantity: 1,
            listed_at_ms: 50,
            options: Vec::new(),
            sold: false,
        }])
        .unwrap();
        let message = encode_consignment_page(&catalog(), &market, &player(1), 3, 0, 231).unwrap();
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 3);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        let _ = reader.read_i16().unwrap();
        let _ = reader.read_i16().unwrap();
        let _ = reader.read_i32().unwrap();
        let _ = reader.read_i32().unwrap();
        let _ = reader.read_u8().unwrap();
        let _ = reader.read_i32().unwrap();
        let _ = reader.read_u8().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 73);
        assert_eq!(reader.read_i16().unwrap(), 0);
    }
}
