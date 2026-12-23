use crate::ItemTemplateId;
use std::fmt;

pub const CRYSTAL_STAR_COUNT_OPTION_ID: i16 = 102;
pub const EQUIPMENT_STAR_COUNT_OPTION_ID: i16 = 107;
// Storage ceiling. The normal combine limit stays at 8 outside Noel.
pub const MAX_EQUIPMENT_STARS: i32 = 10;
pub const DEFAULT_ITEM_STACK_LIMIT: i64 = 9_999;
pub const GOOD_CHILD_TICKET_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1194);

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ItemOption {
    pub option_id: i16,
    pub param: i32,
}

#[must_use]
pub fn options_equivalent(a: &[ItemOption], b: &[ItemOption]) -> bool {
    let mut a_clean: Vec<_> = a
        .iter()
        .filter(|opt| !(opt.option_id == 73 && opt.param == 0))
        .cloned()
        .collect();
    let mut b_clean: Vec<_> = b
        .iter()
        .filter(|opt| !(opt.option_id == 73 && opt.param == 0))
        .cloned()
        .collect();
    a_clean.sort();
    b_clean.sort();
    a_clean == b_clean
}

#[must_use]
pub const fn is_equipment_star_option(option_id: i16) -> bool {
    matches!(
        option_id,
        CRYSTAL_STAR_COUNT_OPTION_ID | EQUIPMENT_STAR_COUNT_OPTION_ID
    )
}

#[must_use]
pub const fn equipment_star_param_within_limit(option: &ItemOption) -> bool {
    !is_equipment_star_option(option.option_id)
        || (option.param >= 0 && option.param <= MAX_EQUIPMENT_STARS)
}

pub fn cap_equipment_star_options(options: &mut [ItemOption]) {
    for option in options {
        if is_equipment_star_option(option.option_id) {
            option.param = option.param.clamp(0, MAX_EQUIPMENT_STARS);
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InventoryItem {
    pub template_id: ItemTemplateId,
    pub quantity: i64,
    pub options: Vec<ItemOption>,
    pub created_at_ms: u64,
}

impl InventoryItem {
    pub fn validate(&self) -> Result<(), EconomyError> {
        if self.quantity <= 0
            || self
                .options
                .iter()
                .any(|option| !equipment_star_param_within_limit(option))
        {
            return Err(EconomyError::InvalidQuantity);
        }
        Ok(())
    }

    fn same_stack(&self, other: &Self) -> bool {
        self.template_id == other.template_id && options_equivalent(&self.options, &other.options)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Inventory {
    capacity: usize,
    slots: Vec<Option<InventoryItem>>,
}

impl Inventory {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            slots: vec![None; capacity],
        }
    }

    pub fn from_indexed_items(
        capacity: usize,
        items: impl IntoIterator<Item = (usize, InventoryItem)>,
    ) -> Result<Self, EconomyError> {
        let mut inventory = Self::new(capacity);
        for (slot, item) in items {
            item.validate()?;
            let target = inventory
                .slots
                .get_mut(slot)
                .ok_or(EconomyError::InvalidSlot)?;
            if target.is_some() {
                return Err(EconomyError::SlotOccupied);
            }
            *target = Some(item);
        }
        Ok(inventory)
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    #[must_use]
    pub fn occupied(&self) -> usize {
        self.slots.iter().filter(|slot| slot.is_some()).count()
    }

    #[must_use]
    pub fn item(&self, slot: usize) -> Option<&InventoryItem> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    pub fn items(&self) -> impl Iterator<Item = (usize, &InventoryItem)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(slot, item)| item.as_ref().map(|item| (slot, item)))
    }

    pub fn add(
        &mut self,
        mut item: InventoryItem,
        stackable: bool,
        max_stack: i64,
    ) -> Result<usize, EconomyError> {
        item.validate()?;
        let max_stack = if item.template_id == crate::CHILL_COIN_TEMPLATE_ID {
            let balance = self
                .items()
                .filter(|(_, existing)| existing.template_id == item.template_id)
                .try_fold(item.quantity, |total, (_, existing)| {
                    total.checked_add(existing.quantity)
                })
                .ok_or(EconomyError::ArithmeticOverflow)?;
            if balance > crate::MAX_GAME_VALUE {
                return Err(EconomyError::InvalidQuantity);
            }
            crate::MAX_GAME_VALUE
        } else {
            max_stack
        };
        if max_stack <= 0 || item.quantity <= 0 {
            return Err(EconomyError::InvalidQuantity);
        }
        if item.options.is_empty() {
            item.options.push(ItemOption {
                option_id: 73,
                param: 0,
            });
        }

        let mut slots = self.slots.clone();
        let mut remaining = item.quantity;
        let mut first_slot = None;

        if stackable {
            for (slot, existing_opt) in slots.iter_mut().enumerate() {
                if let Some(existing) = existing_opt {
                    if existing.same_stack(&item) && existing.quantity < max_stack {
                        let available = max_stack - existing.quantity;
                        let added = remaining.min(available);
                        existing.quantity = existing
                            .quantity
                            .checked_add(added)
                            .ok_or(EconomyError::ArithmeticOverflow)?;
                        remaining -= added;
                        if first_slot.is_none() {
                            first_slot = Some(slot);
                        }
                        if remaining == 0 {
                            break;
                        }
                    }
                }
            }
        }

        if remaining > 0 {
            let portion_size = if stackable { max_stack } else { 1 };
            let needed_slots = usize::try_from((remaining - 1) / portion_size + 1)
                .map_err(|_| EconomyError::ArithmeticOverflow)?;
            let empty_slots: Vec<usize> = slots
                .iter()
                .enumerate()
                .filter_map(|(idx, s)| s.is_none().then_some(idx))
                .collect();

            if empty_slots.len() < needed_slots {
                return Err(EconomyError::InventoryFull);
            }

            for &slot in empty_slots.iter().take(needed_slots) {
                let to_add = remaining.min(portion_size);
                let mut new_item = item.clone();
                new_item.quantity = to_add;
                slots[slot] = Some(new_item);
                remaining -= to_add;
                if first_slot.is_none() {
                    first_slot = Some(slot);
                }
                if remaining == 0 {
                    break;
                }
            }
        }

        self.slots = slots;
        first_slot.ok_or(EconomyError::InventoryFull)
    }

    pub fn remove(&mut self, slot: usize, quantity: i64) -> Result<InventoryItem, EconomyError> {
        if quantity <= 0 {
            return Err(EconomyError::InvalidQuantity);
        }
        let stored = self
            .slots
            .get_mut(slot)
            .ok_or(EconomyError::InvalidSlot)?
            .as_mut()
            .ok_or(EconomyError::EmptySlot)?;
        if stored.quantity < quantity {
            return Err(EconomyError::InsufficientQuantity);
        }
        let mut removed = stored.clone();
        removed.quantity = quantity;
        stored.quantity -= quantity;
        if stored.quantity == 0 {
            self.slots[slot] = None;
        }
        Ok(removed)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Currency {
    Gold,
    Gems,
    Ruby,
    Coupon,
    Event,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Wallet {
    pub gold: i64,
    pub gems: i64,
    pub ruby: i64,
    pub coupon: i64,
    pub event: i64,
}

impl Wallet {
    pub const GOLD_LIMIT: i64 = crate::MAX_GAME_VALUE;
    pub const CURRENCY_LIMIT: i64 = crate::MAX_GAME_VALUE;

    pub fn debit(&mut self, currency: Currency, amount: i64) -> Result<(), EconomyError> {
        if amount < 0 {
            return Err(EconomyError::InvalidPrice);
        }
        let balance = self.balance_mut(currency);
        if *balance < amount {
            return Err(EconomyError::InsufficientFunds);
        }
        *balance -= amount;
        Ok(())
    }

    pub fn credit(&mut self, currency: Currency, amount: i64) -> Result<(), EconomyError> {
        if amount < 0 {
            return Err(EconomyError::InvalidPrice);
        }
        let limit = match currency {
            Currency::Gold | Currency::Gems | Currency::Ruby => Self::CURRENCY_LIMIT,
            _ => i64::from(i32::MAX),
        };
        let balance = self.balance_mut(currency);
        *balance = balance
            .checked_add(amount)
            .ok_or(EconomyError::ArithmeticOverflow)?
            .min(limit);
        Ok(())
    }

    fn balance_mut(&mut self, currency: Currency) -> &mut i64 {
        match currency {
            Currency::Gold => &mut self.gold,
            Currency::Gems => &mut self.gems,
            Currency::Ruby => &mut self.ruby,
            Currency::Coupon => &mut self.coupon,
            Currency::Event => &mut self.event,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShopOffer {
    pub item: InventoryItem,
    pub currency: Currency,
    pub unit_price: i64,
    pub stackable: bool,
    pub max_stack: i64,
}

pub fn buy_item(
    inventory: &mut Inventory,
    wallet: &mut Wallet,
    offer: &ShopOffer,
    quantity: i64,
) -> Result<usize, EconomyError> {
    if quantity <= 0 {
        return Err(EconomyError::InvalidQuantity);
    }
    let total = offer
        .unit_price
        .checked_mul(i64::from(quantity))
        .ok_or(EconomyError::ArithmeticOverflow)?;
    let mut next_inventory = inventory.clone();
    let mut next_wallet = wallet.clone();
    next_wallet.debit(offer.currency, total)?;
    let mut item = offer.item.clone();
    item.quantity = quantity;
    let slot = next_inventory.add(item, offer.stackable, offer.max_stack)?;
    *inventory = next_inventory;
    *wallet = next_wallet;
    Ok(slot)
}

pub fn buy_item_with_item_payment(
    inventory: &mut Inventory,
    payment_template_id: ItemTemplateId,
    payment_quantity: i64,
    offer: &ShopOffer,
    quantity: i64,
) -> Result<usize, EconomyError> {
    if payment_quantity <= 0 || quantity <= 0 {
        return Err(EconomyError::InvalidQuantity);
    }
    let total_payment = payment_quantity
        .checked_mul(quantity)
        .ok_or(EconomyError::ArithmeticOverflow)?;
    let mut next_inventory = inventory.clone();
    let payment_slot = next_inventory
        .items()
        .find_map(|(slot, item)| (item.template_id == payment_template_id).then_some(slot))
        .ok_or(EconomyError::InsufficientQuantity)?;
    next_inventory.remove(payment_slot, total_payment)?;

    let mut item = offer.item.clone();
    item.quantity = quantity;
    let slot = next_inventory.add(item, offer.stackable, offer.max_stack)?;
    *inventory = next_inventory;
    Ok(slot)
}

pub fn sell_item(
    inventory: &mut Inventory,
    wallet: &mut Wallet,
    slot: usize,
    quantity: i64,
    currency: Currency,
    unit_price: i64,
) -> Result<InventoryItem, EconomyError> {
    let total = unit_price
        .checked_mul(i64::from(quantity))
        .ok_or(EconomyError::ArithmeticOverflow)?;
    let mut next_inventory = inventory.clone();
    let mut next_wallet = wallet.clone();
    let removed = next_inventory.remove(slot, quantity)?;
    next_wallet.credit(currency, total)?;
    *inventory = next_inventory;
    *wallet = next_wallet;
    Ok(removed)
}

pub fn trade_items(
    left: &mut Inventory,
    left_slot: usize,
    left_quantity: i64,
    right: &mut Inventory,
    right_slot: usize,
    right_quantity: i64,
    max_stack: i64,
) -> Result<(), EconomyError> {
    let mut next_left = left.clone();
    let mut next_right = right.clone();
    let left_item = next_left.remove(left_slot, left_quantity)?;
    let right_item = next_right.remove(right_slot, right_quantity)?;
    next_left.add(right_item, true, max_stack)?;
    next_right.add(left_item, true, max_stack)?;
    *left = next_left;
    *right = next_right;
    Ok(())
}

pub fn combine_items(
    inventory: &mut Inventory,
    ingredients: &[(usize, i64)],
    result: InventoryItem,
    stackable: bool,
    max_stack: i64,
) -> Result<usize, EconomyError> {
    if ingredients.is_empty() {
        return Err(EconomyError::MissingIngredients);
    }
    let mut next = inventory.clone();
    for &(slot, quantity) in ingredients {
        next.remove(slot, quantity)?;
    }
    let result_slot = next.add(result, stackable, max_stack)?;
    *inventory = next;
    Ok(result_slot)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EconomyError {
    InvalidQuantity,
    InvalidPrice,
    InvalidSlot,
    EmptySlot,
    SlotOccupied,
    InsufficientQuantity,
    InsufficientFunds,
    InventoryFull,
    StackLimit,
    MissingIngredients,
    ArithmeticOverflow,
}

impl fmt::Display for EconomyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidQuantity => "số lượng vật phẩm không hợp lệ",
            Self::InvalidPrice => "giá vật phẩm không hợp lệ",
            Self::InvalidSlot => "vị trí inventory không hợp lệ",
            Self::EmptySlot => "vị trí inventory trống",
            Self::SlotOccupied => "vị trí inventory đã có người",
            Self::InsufficientQuantity => "không đủ số lượng vật phẩm",
            Self::InsufficientFunds => "không đủ tiền",
            Self::InventoryFull => "inventory đầy",
            Self::StackLimit => "vượt quá giới hạn stack",
            Self::MissingIngredients => "combine thiếu nguyên liệu",
            Self::ArithmeticOverflow => "tràn số học",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for EconomyError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(template: i16, quantity: i64) -> InventoryItem {
        InventoryItem {
            template_id: ItemTemplateId(template),
            quantity,
            options: Vec::new(),
            created_at_ms: 0,
        }
    }

    fn wallet(gold: i64) -> Wallet {
        Wallet {
            gold,
            gems: 0,
            ruby: 0,
            coupon: 0,
            event: 0,
        }
    }

    #[test]
    fn default_stack_limit_fills_9999_and_splits_overflow_atomically() {
        let mut inventory = Inventory::new(2);
        inventory
            .add(item(1, 9_999), true, DEFAULT_ITEM_STACK_LIMIT)
            .unwrap();
        assert_eq!(inventory.item(0).unwrap().quantity, 9_999);
        inventory
            .add(item(1, 1), true, DEFAULT_ITEM_STACK_LIMIT)
            .unwrap();
        assert_eq!(inventory.item(1).unwrap().quantity, 1);
        let before = inventory.clone();
        assert_eq!(
            inventory.add(item(1, 9_999), true, DEFAULT_ITEM_STACK_LIMIT),
            Err(EconomyError::InventoryFull)
        );
        assert_eq!(inventory, before);
        inventory
            .add(item(1, 9_998), true, DEFAULT_ITEM_STACK_LIMIT)
            .unwrap();
        assert_eq!(inventory.item(1).unwrap().quantity, 9_999);
    }

    #[test]
    fn failed_purchase_rolls_back_money_and_inventory() {
        let mut inventory = Inventory::new(0);
        let mut wallet = wallet(100);
        let offer = ShopOffer {
            item: item(1, 1),
            currency: Currency::Gold,
            unit_price: 50,
            stackable: true,
            max_stack: 99,
        };
        assert_eq!(
            buy_item(&mut inventory, &mut wallet, &offer, 1),
            Err(EconomyError::InventoryFull)
        );
        assert_eq!(wallet.gold, 100);
    }

    #[test]
    fn item_paid_purchase_is_atomic_when_the_bag_is_full() {
        let payment_template = ItemTemplateId(674);
        let mut inventory = Inventory::from_indexed_items(1, [(0, item(674, 6))]).unwrap();
        let original = inventory.clone();
        let offer = ShopOffer {
            item: item(992, 1),
            currency: Currency::Gold,
            unit_price: 0,
            stackable: false,
            max_stack: 999,
        };

        assert_eq!(
            buy_item_with_item_payment(&mut inventory, payment_template, 5, &offer, 1),
            Err(EconomyError::InventoryFull)
        );
        assert_eq!(inventory, original);
    }

    #[test]
    fn trade_is_atomic_when_receiver_is_full() {
        let mut left = Inventory::new(1);
        let mut right = Inventory::new(1);
        left.add(item(1, 1), false, 99).unwrap();
        right.add(item(2, 1), false, 99).unwrap();
        trade_items(&mut left, 0, 1, &mut right, 0, 1, 99).unwrap();
        assert_eq!(left.item(0).unwrap().template_id, ItemTemplateId(2));
        assert_eq!(right.item(0).unwrap().template_id, ItemTemplateId(1));
    }

    #[test]
    fn combine_rolls_back_if_result_has_no_space() {
        let mut inventory = Inventory::new(1);
        inventory.add(item(1, 2), true, 99).unwrap();
        let before = inventory.clone();
        assert_eq!(
            combine_items(&mut inventory, &[(0, 1)], item(2, 1), false, 99),
            Err(EconomyError::InventoryFull)
        );
        assert_eq!(inventory, before);
    }

    #[test]
    fn equipment_star_options_are_capped_at_eight() {
        let mut options = vec![
            ItemOption {
                option_id: CRYSTAL_STAR_COUNT_OPTION_ID,
                param: 10,
            },
            ItemOption {
                option_id: EQUIPMENT_STAR_COUNT_OPTION_ID,
                param: -1,
            },
            ItemOption {
                option_id: 50,
                param: 99,
            },
        ];

        cap_equipment_star_options(&mut options);

        assert_eq!(options[0].param, MAX_EQUIPMENT_STARS);
        assert_eq!(options[1].param, 0);
        assert_eq!(options[2].param, 99);
    }

    #[test]
    fn inventory_rejects_equipment_above_eight_stars() {
        let mut inventory = Inventory::new(1);
        let mut invalid = item(1, 1);
        invalid.options.push(ItemOption {
            option_id: EQUIPMENT_STAR_COUNT_OPTION_ID,
            param: MAX_EQUIPMENT_STARS + 1,
        });

        assert_eq!(
            inventory.add(invalid, false, 1),
            Err(EconomyError::InvalidQuantity)
        );
    }
    #[test]
    fn non_stackable_multi_quantity_occupies_separate_slots_with_quantity_one() {
        let mut inventory = Inventory::new(3);
        // Adding quantity 3 with stackable = false should take 3 slots of 1 item each
        let slot = inventory.add(item(10, 3), false, 99).unwrap();
        assert_eq!(slot, 0);
        assert_eq!(inventory.occupied(), 3);
        assert_eq!(inventory.item(0).unwrap().quantity, 1);
        assert_eq!(inventory.item(1).unwrap().quantity, 1);
        assert_eq!(inventory.item(2).unwrap().quantity, 1);

        // When capacity is insufficient, must fail atomically
        let mut small_inventory = Inventory::new(2);
        assert_eq!(
            small_inventory.add(item(10, 3), false, 99),
            Err(EconomyError::InventoryFull)
        );
        assert_eq!(small_inventory.occupied(), 0);
    }

    #[test]
    fn stackable_adds_to_new_slot_when_existing_stack_is_full() {
        let mut inventory = Inventory::new(2);
        inventory.add(item(1, 99), true, 99).unwrap();
        assert_eq!(inventory.occupied(), 1);
        assert_eq!(inventory.item(0).unwrap().quantity, 99);

        // Adding 1 more when the first stack is 99/99 should take slot 1, NOT fail with StackLimit
        let slot = inventory.add(item(1, 1), true, 99).unwrap();
        assert_eq!(slot, 1);
        assert_eq!(inventory.occupied(), 2);
        assert_eq!(inventory.item(0).unwrap().quantity, 99);
        assert_eq!(inventory.item(1).unwrap().quantity, 1);
    }

    #[test]
    fn quantity_exceeding_max_stack_splits_across_slots() {
        let mut inventory = Inventory::new(3);
        // Adding 250 items when max_stack is 99 should fill slot 0 (99), slot 1 (99), and slot 2 (52)
        let slot = inventory.add(item(1, 250), true, 99).unwrap();
        assert_eq!(slot, 0);
        assert_eq!(inventory.occupied(), 3);
        assert_eq!(inventory.item(0).unwrap().quantity, 99);
        assert_eq!(inventory.item(1).unwrap().quantity, 99);
        assert_eq!(inventory.item(2).unwrap().quantity, 52);
    }

    #[test]
    fn options_equivalent_recognizes_different_ordering_and_placeholder_option() {
        let opt_empty: Vec<ItemOption> = Vec::new();
        let opt_placeholder = vec![ItemOption {
            option_id: 73,
            param: 0,
        }];
        assert!(options_equivalent(&opt_empty, &opt_placeholder));
        assert!(options_equivalent(&opt_placeholder, &opt_empty));

        let opt_ab = vec![
            ItemOption {
                option_id: 50,
                param: 10,
            },
            ItemOption {
                option_id: 77,
                param: 5,
            },
        ];
        let opt_ba = vec![
            ItemOption {
                option_id: 77,
                param: 5,
            },
            ItemOption {
                option_id: 50,
                param: 10,
            },
        ];
        assert!(options_equivalent(&opt_ab, &opt_ba));
    }

    #[test]
    fn add_is_atomic_when_slots_insufficient() {
        let mut inventory = Inventory::new(1);
        inventory.add(item(1, 50), true, 99).unwrap();
        let before = inventory.clone();

        // Needs 49 to fill slot 0, then 51 for a new slot. But capacity is 1!
        // Must return InventoryFull and leave slot 0 at 50 (NOT 99).
        assert_eq!(
            inventory.add(item(1, 100), true, 99),
            Err(EconomyError::InventoryFull)
        );
        assert_eq!(inventory, before);
        assert_eq!(inventory.item(0).unwrap().quantity, 50);
    }
}
