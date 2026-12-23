use nro_data::{GameCatalog, ItemTemplate};
use nro_domain::{Gender, ItemOption, ItemStack, PlayerSnapshot, options_equivalent};
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemTransferKind {
    BoxToBodyOrBag,
    BagToBox,
    BodyToBox,
    BagToBody,
    BodyToBag,
    BagToPetBody,
    PetBodyToBag,
}

impl TryFrom<i8> for ItemTransferKind {
    type Error = ItemTransferError;

    fn try_from(value: i8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::BoxToBodyOrBag),
            1 => Ok(Self::BagToBox),
            3 => Ok(Self::BodyToBox),
            4 => Ok(Self::BagToBody),
            5 => Ok(Self::BodyToBag),
            6 => Ok(Self::BagToPetBody),
            7 => Ok(Self::PetBodyToBag),
            _ => Err(ItemTransferError::UnsupportedTransfer(value)),
        }
    }
}

// Each flag drives a separate Java refresh packet; they are intentionally independent.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ItemTransferOutcome {
    pub bag_changed: bool,
    pub body_changed: bool,
    pub pet_body_changed: bool,
    pub box_changed: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ItemTransferError {
    UnsupportedTransfer(i8),
    InvalidSlot,
    EmptySlot,
    UnknownTemplate(i16),
    NotEquipment,
    WrongGender,
    InsufficientPower,
    InventoryFull,
    BoxFull,
    StorageForbidden,
    SpecialItemUnsupported,
    PetUnavailable,
    PetPowerRequired,
    ArithmeticOverflow,
    InvalidState,
}

impl fmt::Display for ItemTransferError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedTransfer(value) => {
                write!(
                    formatter,
                    "Thao tác chuyển vật phẩm {value} chưa được hỗ trợ"
                )
            }
            Self::InvalidSlot => formatter.write_str("Vị trí trang bị không hợp lệ"),
            Self::EmptySlot => formatter.write_str("Ô trang bị đang trống"),
            Self::UnknownTemplate(value) => {
                write!(formatter, "Không tìm thấy dữ liệu vật phẩm {value}")
            }
            Self::NotEquipment => formatter.write_str("Vật phẩm này không thể trang bị"),
            Self::WrongGender => {
                formatter.write_str("Trang bị không phù hợp với hành tinh của bạn")
            }
            Self::InsufficientPower => formatter.write_str("Chưa đủ sức mạnh để sử dụng trang bị"),
            Self::InventoryFull => formatter.write_str("Hành trang đã đầy"),
            Self::BoxFull => formatter.write_str("Rương đồ đã đầy"),
            Self::StorageForbidden => formatter.write_str("Vật phẩm này không thể cất vào rương"),
            Self::SpecialItemUnsupported => {
                formatter.write_str("Chưa hỗ trợ vật phẩm đặc biệt này")
            }
            Self::PetUnavailable => formatter.write_str("Đệ tử không khả dụng"),
            Self::PetPowerRequired => {
                formatter.write_str("Đệ tử phải đạt 1tr5 sức mạnh mới có thể mặc")
            }
            Self::ArithmeticOverflow => formatter.write_str("Số lượng vật phẩm vượt quá giới hạn"),
            Self::InvalidState => formatter.write_str("Dữ liệu hành trang không hợp lệ"),
        }
    }
}

impl std::error::Error for ItemTransferError {}

pub fn transfer_item(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    kind: ItemTransferKind,
    source_slot: usize,
    now_ms: u64,
) -> Result<ItemTransferOutcome, ItemTransferError> {
    player.ensure_valid_capacities();
    player
        .validate()
        .map_err(|_| ItemTransferError::InvalidState)?;
    let mut next = player.clone();
    next.bind_point_item_types(
        catalog
            .items
            .values()
            .map(|template| (template.id, template.item_type)),
    );
    let outcome = match kind {
        ItemTransferKind::BoxToBodyOrBag => {
            box_to_body_or_bag(catalog, &mut next, source_slot, now_ms)?
        }
        ItemTransferKind::BagToBox => bag_to_box(catalog, &mut next, source_slot, now_ms)?,
        ItemTransferKind::BodyToBox => body_to_box(&mut next, source_slot, now_ms)?,
        ItemTransferKind::BagToBody => bag_to_body(catalog, &mut next, source_slot, now_ms)?,
        ItemTransferKind::BodyToBag => body_to_bag(&mut next, source_slot, now_ms)?,
        ItemTransferKind::BagToPetBody => bag_to_pet_body(catalog, &mut next, source_slot, now_ms)?,
        ItemTransferKind::PetBodyToBag => pet_body_to_bag(&mut next, source_slot, now_ms)?,
    };
    if outcome.body_changed || outcome.pet_body_changed {
        next.refresh_derived_vitals_at(now_ms);
    }
    if outcome.pet_body_changed {
        let pet = next.pet.as_mut().ok_or(ItemTransferError::PetUnavailable)?;
        pet.validate()
            .map_err(|_| ItemTransferError::InvalidState)?;
    }
    next.validate()
        .map_err(|_| ItemTransferError::InvalidState)?;
    *player = next;
    Ok(outcome)
}

fn bag_to_box(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    source_slot: usize,
    now_ms: u64,
) -> Result<ItemTransferOutcome, ItemTransferError> {
    let source = slot_item(&player.inventory, player.inventory_capacity, source_slot)?.clone();
    if matches!(source.template_id.0, 457 | 1705) {
        return Err(ItemTransferError::StorageForbidden);
    }
    let item = take_slot(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        source_slot,
        now_ms,
    )?;
    let add_res = add_item(
        catalog,
        &mut player.box_items,
        player.box_capacity,
        &mut player.box_slot_created_at_ms,
        item,
    );
    if let Err(ItemTransferError::InventoryFull) = add_res {
        return Err(ItemTransferError::BoxFull);
    }
    add_res?;
    compact_slots(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
    )?;
    Ok(ItemTransferOutcome {
        bag_changed: true,
        box_changed: true,
        ..ItemTransferOutcome::default()
    })
}

fn body_to_box(
    player: &mut PlayerSnapshot,
    source_slot: usize,
    now_ms: u64,
) -> Result<ItemTransferOutcome, ItemTransferError> {
    let target_slot =
        first_empty(&player.box_items, player.box_capacity).ok_or(ItemTransferError::BoxFull)?;
    let item = take_slot(
        &mut player.equipment,
        player.equipment_capacity,
        &mut player.equipment_slot_created_at_ms,
        source_slot,
        now_ms,
    )?;
    put_empty_slot(
        &mut player.box_items,
        player.box_capacity,
        &mut player.box_slot_created_at_ms,
        target_slot,
        item,
    )?;
    Ok(ItemTransferOutcome {
        body_changed: true,
        box_changed: true,
        ..ItemTransferOutcome::default()
    })
}

fn bag_to_body(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    source_slot: usize,
    now_ms: u64,
) -> Result<ItemTransferOutcome, ItemTransferError> {
    let empty_clock = player
        .inventory
        .iter()
        .find(|item| usize::from(item.slot) == source_slot)
        .and_then(|item| {
            let template = catalog.items.get(&item.template_id)?;
            let target_slot = equipment_slot(template.item_type)?;
            if player
                .equipment
                .iter()
                .any(|item| usize::from(item.slot) == target_slot)
            {
                None
            } else {
                player
                    .equipment_slot_created_at_ms
                    .get(target_slot)
                    .copied()
            }
        });
    let outcome = put_body(catalog, player, source_slot, now_ms)?;
    if let Some(clock) = empty_clock {
        player.inventory_slot_created_at_ms[source_slot] = clock;
    }
    Ok(outcome)
}

fn put_body(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    source_slot: usize,
    now_ms: u64,
) -> Result<ItemTransferOutcome, ItemTransferError> {
    let source = slot_item(&player.inventory, player.inventory_capacity, source_slot)?.clone();
    let template = item_template(catalog, &source)?;
    let target_slot = equipment_slot(template.item_type).ok_or(ItemTransferError::NotEquipment)?;
    validate_equipment(player, &source, template)?;
    if target_slot >= player.equipment_capacity {
        return Err(ItemTransferError::InvalidSlot);
    }

    let item = take_slot(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        source_slot,
        now_ms,
    )?;
    let replaced = replace_slot(
        &mut player.equipment,
        player.equipment_capacity,
        &mut player.equipment_slot_created_at_ms,
        target_slot,
        item,
    )?;
    if let Some(replaced) = replaced {
        put_empty_slot(
            &mut player.inventory,
            player.inventory_capacity,
            &mut player.inventory_slot_created_at_ms,
            source_slot,
            replaced,
        )?;
    }
    Ok(ItemTransferOutcome {
        bag_changed: true,
        body_changed: true,
        ..ItemTransferOutcome::default()
    })
}

fn body_to_bag(
    player: &mut PlayerSnapshot,
    source_slot: usize,
    now_ms: u64,
) -> Result<ItemTransferOutcome, ItemTransferError> {
    let target_slot = first_empty(&player.inventory, player.inventory_capacity)
        .ok_or(ItemTransferError::InventoryFull)?;
    let item = take_slot(
        &mut player.equipment,
        player.equipment_capacity,
        &mut player.equipment_slot_created_at_ms,
        source_slot,
        now_ms,
    )?;
    put_empty_slot(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        target_slot,
        item,
    )?;
    Ok(ItemTransferOutcome {
        bag_changed: true,
        body_changed: true,
        ..ItemTransferOutcome::default()
    })
}

fn bag_to_pet_body(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    source_slot: usize,
    now_ms: u64,
) -> Result<ItemTransferOutcome, ItemTransferError> {
    let pet = player
        .pet
        .as_ref()
        .ok_or(ItemTransferError::PetUnavailable)?;
    if pet.power < 1_500_000 {
        return Err(ItemTransferError::PetPowerRequired);
    }
    let source = slot_item(&player.inventory, player.inventory_capacity, source_slot)?;
    let template = item_template(catalog, source)?;
    let empty_clock = equipment_slot(template.item_type).and_then(|target_slot| {
        if pet
            .equipment
            .iter()
            .any(|item| usize::from(item.slot) == target_slot)
        {
            None
        } else {
            pet.equipment_slot_created_at_ms.get(target_slot).copied()
        }
    });
    let outcome = put_pet_body(catalog, player, source_slot, now_ms)?;
    if let Some(clock) = empty_clock {
        player.inventory_slot_created_at_ms[source_slot] = clock;
    }
    Ok(outcome)
}

fn put_pet_body(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    source_slot: usize,
    now_ms: u64,
) -> Result<ItemTransferOutcome, ItemTransferError> {
    let pet = player
        .pet
        .as_mut()
        .ok_or(ItemTransferError::PetUnavailable)?;
    let source = slot_item(&player.inventory, player.inventory_capacity, source_slot)?.clone();
    let template = item_template(catalog, &source)?;
    let target_slot = equipment_slot(template.item_type).ok_or(ItemTransferError::NotEquipment)?;
    validate_equipment_requirements(pet.gender, pet.power, &source, template)?;
    if template.item_type == 32 && pet.equipment_capacity < 7 {
        pet.equipment_capacity = 7;
        pet.equipment_slot_created_at_ms.resize(7, 0);
    }
    if pet.type_pet == 1 && matches!(template.item_type, 23 | 24) && pet.equipment_capacity < 10 {
        pet.equipment_capacity = 10;
        pet.equipment_slot_created_at_ms.resize(10, 0);
    }
    if pet.type_pet>=1
        && template.item_type == 11
        && pet.equipment_capacity < 9
    {
        pet.equipment_capacity = 9;
        pet.equipment_slot_created_at_ms.resize(9, 0);
    }
    if target_slot == 8 && pet.type_pet < 1 {
        return Err(ItemTransferError::InvalidSlot);
    }
    if target_slot == 9 && nro_domain::is_admin_pet_type(pet.type_pet) {
        return Err(ItemTransferError::InvalidSlot);
    }
    if target_slot >= pet.equipment_capacity {
        return Err(ItemTransferError::InvalidSlot);
    }

    let item = take_slot(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        source_slot,
        now_ms,
    )?;
    let pet = player
        .pet
        .as_mut()
        .ok_or(ItemTransferError::PetUnavailable)?;
    let replaced = replace_slot(
        &mut pet.equipment,
        pet.equipment_capacity,
        &mut pet.equipment_slot_created_at_ms,
        target_slot,
        item,
    )?;
    if let Some(replaced) = replaced {
        put_empty_slot(
            &mut player.inventory,
            player.inventory_capacity,
            &mut player.inventory_slot_created_at_ms,
            source_slot,
            replaced,
        )?;
    }
    Ok(ItemTransferOutcome {
        bag_changed: true,
        pet_body_changed: true,
        ..ItemTransferOutcome::default()
    })
}

fn pet_body_to_bag(
    player: &mut PlayerSnapshot,
    source_slot: usize,
    now_ms: u64,
) -> Result<ItemTransferOutcome, ItemTransferError> {
    let target_slot = first_empty(&player.inventory, player.inventory_capacity)
        .ok_or(ItemTransferError::InventoryFull)?;
    let pet = player
        .pet
        .as_mut()
        .ok_or(ItemTransferError::PetUnavailable)?;
    let item = take_slot(
        &mut pet.equipment,
        pet.equipment_capacity,
        &mut pet.equipment_slot_created_at_ms,
        source_slot,
        now_ms,
    )?;
    put_empty_slot(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        target_slot,
        item,
    )?;
    Ok(ItemTransferOutcome {
        bag_changed: true,
        pet_body_changed: true,
        ..ItemTransferOutcome::default()
    })
}

fn box_to_body_or_bag(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    source_slot: usize,
    now_ms: u64,
) -> Result<ItemTransferOutcome, ItemTransferError> {
    let source = slot_item(&player.box_items, player.box_capacity, source_slot)?.clone();
    let template = item_template(catalog, &source)?;
    if let Some(target_slot) = automatic_equipment_slot(template.item_type)
        && target_slot < player.equipment_capacity
        && slot_is_empty(&player.equipment, target_slot)
        && validate_equipment(player, &source, template).is_ok()
    {
        let item = take_slot(
            &mut player.box_items,
            player.box_capacity,
            &mut player.box_slot_created_at_ms,
            source_slot,
            now_ms,
        )?;
        put_empty_slot(
            &mut player.equipment,
            player.equipment_capacity,
            &mut player.equipment_slot_created_at_ms,
            target_slot,
            item,
        )?;
        return Ok(ItemTransferOutcome {
            body_changed: true,
            box_changed: true,
            ..ItemTransferOutcome::default()
        });
    }

    if matches!(template.item_type, 9 | 10 | 34) || matches!(source.template_id.0, 517 | 518 | 1627)
    {
        return Err(ItemTransferError::SpecialItemUnsupported);
    }
    let item = take_slot(
        &mut player.box_items,
        player.box_capacity,
        &mut player.box_slot_created_at_ms,
        source_slot,
        now_ms,
    )?;
    add_item(
        catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        item,
    )?;
    compact_slots(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
    )?;
    Ok(ItemTransferOutcome {
        bag_changed: true,
        box_changed: true,
        ..ItemTransferOutcome::default()
    })
}

fn options_equivalent_excluding(a: &[ItemOption], b: &[ItemOption], exclude_id: i16) -> bool {
    let mut a_clean: Vec<_> = a
        .iter()
        .filter(|opt| !(opt.option_id == 73 && opt.param == 0) && opt.option_id != exclude_id)
        .cloned()
        .collect();
    let mut b_clean: Vec<_> = b
        .iter()
        .filter(|opt| !(opt.option_id == 73 && opt.param == 0) && opt.option_id != exclude_id)
        .cloned()
        .collect();
    a_clean.sort();
    b_clean.sort();
    a_clean == b_clean
}

#[must_use]
pub fn is_incremental_item(template_id: i16, item_type: i8) -> bool {
    !matches!(
        item_type,
        0..=5 | 11 | 21 | 23 | 24 | 32 | 35 | 36 | 72 | 75 | 98 | 99
    ) && (matches!(template_id, 521 | 590 | 933 | 1523 | 1524) || item_type == 33)
}

pub fn add_item(
    catalog: &GameCatalog,
    items: &mut Vec<ItemStack>,
    capacity: usize,
    slot_created_at_ms: &mut [u64],
    mut item: ItemStack,
) -> Result<(), ItemTransferError> {
    if slot_created_at_ms.len() != capacity {
        return Err(ItemTransferError::InvalidState);
    }
    if item.quantity <= 0 {
        return Err(ItemTransferError::InvalidState);
    }
    if item.template_id == nro_domain::CHILL_COIN_TEMPLATE_ID {
        let total = items
            .iter()
            .filter(|existing| existing.template_id == item.template_id)
            .try_fold(item.quantity, |total, existing| {
                total.checked_add(existing.quantity)
            })
            .ok_or(ItemTransferError::InvalidState)?;
        if total > nro_domain::MAX_GAME_VALUE {
            return Err(ItemTransferError::InvalidState);
        }
    }
    let template = item_template(catalog, &item)?;
    if item.options.is_empty() {
        item.options.push(ItemOption {
            option_id: 73,
            param: 0,
        });
    }
    if is_incremental_item(item.template_id.0, template.item_type) {
        if let Some(pos) = item
            .options
            .iter()
            .position(|option| matches!(option.option_id, 1 | 31))
        {
            let inc_id = item.options[pos].option_id;
            let inc_points = item.options[pos]
                .param
                .saturating_mul(i32::try_from(item.quantity.max(1)).unwrap_or(i32::MAX));
            if let Some(existing) = items.iter_mut().find(|existing| {
                existing.template_id == item.template_id
                    && options_equivalent_excluding(&existing.options, &item.options, inc_id)
            }) {
                if let Some(existing_option) = existing
                    .options
                    .iter_mut()
                    .find(|option| option.option_id == inc_id)
                {
                    existing_option.param = existing_option.param.saturating_add(inc_points);
                    return Ok(());
                }
            }
            item.options[pos].param = inc_points;
            item.quantity = 1;
        }
    }

    let mut next_items = items.clone();
    let mut next_created = slot_created_at_ms.to_vec();

    if template.is_up_to_up {
        next_items.sort_by_key(|existing| existing.slot);
        let max_stack = nro_domain::item_stack_limit(item.template_id);

        for existing in next_items.iter_mut().filter(|existing| {
            existing.template_id == item.template_id
                && options_equivalent(&existing.options, &item.options)
        }) {
            if existing.quantity < max_stack {
                let available = max_stack - existing.quantity;
                let added = item.quantity.min(available);
                existing.quantity += added;
                item.quantity -= added;
                if item.quantity == 0 {
                    *items = next_items;
                    return Ok(());
                }
            }
        }
    }

    if item.quantity > 0 {
        let portion_size = if template.is_up_to_up {
            nro_domain::item_stack_limit(item.template_id)
        } else {
            1
        };
        let needed_slots = usize::try_from((item.quantity - 1) / portion_size + 1)
            .map_err(|_| ItemTransferError::InvalidState)?;
        let empty_slots: Vec<usize> = (0..capacity)
            .filter(|slot| slot_is_empty(&next_items, *slot))
            .collect();

        if empty_slots.len() < needed_slots {
            return Err(ItemTransferError::InventoryFull);
        }

        for &target_slot in empty_slots.iter().take(needed_slots) {
            let to_add = item.quantity.min(portion_size);
            let mut delivered = item.clone();
            delivered.quantity = to_add;
            put_empty_slot(
                &mut next_items,
                capacity,
                &mut next_created,
                target_slot,
                delivered,
            )?;
            item.quantity -= to_add;
            if item.quantity == 0 {
                break;
            }
        }
    }

    *items = next_items;
    slot_created_at_ms.copy_from_slice(&next_created);
    Ok(())
}

fn validate_equipment(
    player: &PlayerSnapshot,
    item: &ItemStack,
    template: &ItemTemplate,
) -> Result<(), ItemTransferError> {
    if equipment_slot(template.item_type).is_none() {
        return Err(ItemTransferError::NotEquipment);
    }
    let gender = match player.gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    };
    validate_equipment_requirements(gender, player.power, item, template)
}

fn validate_equipment_requirements(
    gender: i8,
    power: i64,
    item: &ItemStack,
    template: &ItemTemplate,
) -> Result<(), ItemTransferError> {
    if equipment_slot(template.item_type).is_none() {
        return Err(ItemTransferError::NotEquipment);
    }
    if template.gender < 3 && template.gender != gender {
        return Err(ItemTransferError::WrongGender);
    }
    let required_power = item
        .options
        .iter()
        .find(|option| option.option_id == 21)
        .map_or(Ok(i64::from(template.power_required)), |option| {
            i64::from(option.param)
                .checked_mul(1_000_000_000)
                .ok_or(ItemTransferError::ArithmeticOverflow)
        })?;
    if power < required_power {
        return Err(ItemTransferError::InsufficientPower);
    }
    Ok(())
}

fn item_template<'a>(
    catalog: &'a GameCatalog,
    item: &ItemStack,
) -> Result<&'a ItemTemplate, ItemTransferError> {
    catalog
        .items
        .get(&item.template_id)
        .ok_or(ItemTransferError::UnknownTemplate(item.template_id.0))
}

pub(crate) fn equipment_slot(item_type: i8) -> Option<usize> {
    match item_type {
        0..=5 => usize::try_from(item_type).ok(),
        32 => Some(6),
        21 => Some(7),
        11 => Some(8),
        23 | 24 => Some(9),
        35 => Some(10),
        99 => Some(11),
        98 => Some(12),
        _ => None,
    }
}

fn automatic_equipment_slot(item_type: i8) -> Option<usize> {
    match item_type {
        0..=5 => usize::try_from(item_type).ok(),
        32 => Some(6),
        _ => None,
    }
}

fn slot_item(
    items: &[ItemStack],
    capacity: usize,
    slot: usize,
) -> Result<&ItemStack, ItemTransferError> {
    if slot >= capacity {
        return Err(ItemTransferError::InvalidSlot);
    }
    items
        .iter()
        .find(|item| usize::from(item.slot) == slot)
        .ok_or(ItemTransferError::EmptySlot)
}

fn take_slot(
    items: &mut Vec<ItemStack>,
    capacity: usize,
    slot_created_at_ms: &mut [u64],
    slot: usize,
    now_ms: u64,
) -> Result<ItemStack, ItemTransferError> {
    if slot >= capacity || slot_created_at_ms.len() != capacity {
        return Err(ItemTransferError::InvalidSlot);
    }
    let index = items
        .iter()
        .position(|item| usize::from(item.slot) == slot)
        .ok_or(ItemTransferError::EmptySlot)?;
    slot_created_at_ms[slot] = now_ms;
    Ok(items.remove(index))
}

fn replace_slot(
    items: &mut Vec<ItemStack>,
    capacity: usize,
    slot_created_at_ms: &mut [u64],
    slot: usize,
    mut item: ItemStack,
) -> Result<Option<ItemStack>, ItemTransferError> {
    if slot >= capacity || slot_created_at_ms.len() != capacity {
        return Err(ItemTransferError::InvalidSlot);
    }
    let replaced = items
        .iter()
        .position(|existing| usize::from(existing.slot) == slot)
        .map(|index| items.remove(index));
    item.slot = u16::try_from(slot).map_err(|_| ItemTransferError::InvalidSlot)?;
    slot_created_at_ms[slot] = item.created_at_ms;
    items.push(item);
    items.sort_by_key(|existing| existing.slot);
    Ok(replaced)
}

fn put_empty_slot(
    items: &mut Vec<ItemStack>,
    capacity: usize,
    slot_created_at_ms: &mut [u64],
    slot: usize,
    item: ItemStack,
) -> Result<(), ItemTransferError> {
    if !slot_is_empty(items, slot) {
        return Err(ItemTransferError::InvalidState);
    }
    replace_slot(items, capacity, slot_created_at_ms, slot, item).map(|_| ())
}

pub fn compact_slots(
    items: &mut [ItemStack],
    capacity: usize,
    slot_created_at_ms: &mut [u64],
) -> Result<(), ItemTransferError> {
    if slot_created_at_ms.len() != capacity {
        return Err(ItemTransferError::InvalidState);
    }
    items.sort_by_key(|item| item.slot);
    let mut item_times = Vec::with_capacity(items.len());
    for item in items.iter() {
        let old_slot = usize::from(item.slot);
        let time = slot_created_at_ms
            .get(old_slot)
            .copied()
            .unwrap_or(item.created_at_ms);
        item_times.push(time);
    }
    for (idx, (item, time)) in items.iter_mut().zip(item_times).enumerate() {
        item.slot = u16::try_from(idx).map_err(|_| ItemTransferError::InvalidSlot)?;
        slot_created_at_ms[idx] = time;
    }

    Ok(())
}

fn first_empty(items: &[ItemStack], capacity: usize) -> Option<usize> {
    (0..capacity).find(|slot| slot_is_empty(items, *slot))
}

fn slot_is_empty(items: &[ItemStack], slot: usize) -> bool {
    !items.iter().any(|item| usize::from(item.slot) == slot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::ItemTemplate;
    use nro_domain::{AccountId, ItemTemplateId, PetSnapshot};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    include!("equipment_admission_tests.rs");
    include!("equipment_admission_controls.rs");
    include!("pet_training_armor_tests.rs");

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        for template in [
            template(100, 2, 0, false),
            template(101, 0, 0, false),
            template(102, 0, 0, false),
            template_with_power(103, 0, 0, 2_000_000),
            template(200, 12, 3, true),
            template(201, 12, 3, false),
            template(300, 11, 3, false),
            template(301, 35, 0, false),
            template(590, 27, 3, false),
        ] {
            catalog.items.insert(template.id, template);
        }
        catalog
    }

    fn template_with_power(
        id: i16,
        item_type: i8,
        gender: i8,
        power_required: i32,
    ) -> ItemTemplate {
        let mut t = template(id, item_type, gender, false);
        t.power_required = power_required;
        t
    }

    fn template(id: i16, item_type: i8, gender: i8, is_up_to_up: bool) -> ItemTemplate {
        ItemTemplate {
            id: ItemTemplateId(id),
            name: format!("item {id}"),
            item_type,
            gender,
            description: String::new(),
            level: 0,
            power_required: 0,
            icon_id: 0,
            part: -1,
            is_up_to_up,
            gold: 0,
            gems: 0,
            head: -1,
            body: -1,
            leg: -1,
        }
    }

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "tester".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        repository.load_by_account(AccountId(1)).unwrap().unwrap()
    }

    fn item(slot: u16, template_id: i16, quantity: i64, created_at_ms: u64) -> ItemStack {
        ItemStack {
            slot,
            template_id: ItemTemplateId(template_id),
            quantity,
            options: vec![ItemOption {
                option_id: 73,
                param: 0,
            }],
            created_at_ms,
        }
    }

    fn pet(gender: i8, power: i64) -> PetSnapshot {
        PetSnapshot {
            type_pet: 0,
            gender,
            name: "disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 0,
            limit_power: 0,
            power,
            potential: 0,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 0,
            base_critical: 0,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 100,
            mp: 100,
            equipment: Vec::new(),
            equipment_capacity: 6,
            equipment_slot_created_at_ms: vec![0; 6],
            skills: Vec::new(),
        }
    }

    #[test]
    fn bag_to_body_swaps_equipment_atomically() {
        let catalog = catalog();
        let mut player = player();
        player.inventory.push(item(5, 101, 1, 500));
        player.inventory_slot_created_at_ms[5] = 500;
        let old_body = player.equipment[0].template_id;

        let outcome =
            transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 5, 900).unwrap();

        assert!(outcome.body_changed && outcome.bag_changed);
        assert_eq!(player.equipment[0].template_id, ItemTemplateId(101));
        assert_eq!(player.inventory[0].slot, 5);
        assert_eq!(player.inventory[0].template_id, old_body);
    }

    #[test]
    fn flag_bag_equips_to_java_body_slot_eight() {
        let catalog = catalog();
        let mut player = player();
        player.inventory.push(item(5, 300, 1, 500));
        player.inventory_slot_created_at_ms[5] = 500;

        let outcome =
            transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 5, 900).unwrap();

        assert!(outcome.body_changed && outcome.bag_changed);
        assert_eq!(
            player
                .equipment
                .iter()
                .find(|item| item.slot == 8)
                .map(|item| item.template_id),
            Some(ItemTemplateId(300))
        );
        assert!(player.inventory.iter().all(|item| item.slot != 5));
    }

    #[test]
    fn pet_follow_equips_to_java_body_slot_ten() {
        let catalog = catalog();
        let mut player = player();
        player.inventory.push(item(5, 301, 1, 500));
        player.inventory_slot_created_at_ms[5] = 500;

        let outcome =
            transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 5, 900).unwrap();

        assert!(outcome.body_changed && outcome.bag_changed);
        assert_eq!(
            player
                .equipment
                .iter()
                .find(|item| item.slot == 10)
                .map(|item| item.template_id),
            Some(ItemTemplateId(301))
        );
        assert!(player.inventory.iter().all(|item| item.slot != 5));
    }

    #[test]
    fn full_bag_rolls_back_unequip() {
        let mut player = player();
        player.inventory = (0..player.inventory_capacity)
            .map(|slot| item(u16::try_from(slot).unwrap(), 201, 1, slot as u64))
            .collect();
        for (slot, created_at_ms) in player.inventory_slot_created_at_ms.iter_mut().enumerate() {
            *created_at_ms = slot as u64;
        }
        let before = player.clone();

        assert_eq!(
            transfer_item(&catalog(), &mut player, ItemTransferKind::BodyToBag, 0, 900,),
            Err(ItemTransferError::InventoryFull)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn bag_to_pet_body_swaps_the_exact_source_slot_atomically() {
        let catalog = catalog();
        let mut player = player();
        let mut disciple = pet(0, 1_500_000);
        disciple.equipment.push(item(0, 101, 1, 100));
        disciple.equipment_slot_created_at_ms[0] = 100;
        player.pet = Some(disciple);
        player.inventory.push(item(5, 102, 1, 500));
        player.inventory_slot_created_at_ms[5] = 500;

        let outcome = transfer_item(
            &catalog,
            &mut player,
            ItemTransferKind::BagToPetBody,
            5,
            900,
        )
        .unwrap();

        assert!(outcome.bag_changed && outcome.pet_body_changed);
        assert!(!outcome.body_changed);
        assert_eq!(
            player.pet.as_ref().unwrap().equipment[0].template_id,
            ItemTemplateId(102)
        );
        assert_eq!(player.inventory[0].slot, 5);
        assert_eq!(player.inventory[0].template_id, ItemTemplateId(101));
    }

    #[test]
    fn pet_equipment_rejects_low_power_and_wrong_gender_without_mutation() {
        let catalog = catalog();
        let mut low_power = player();
        low_power.pet = Some(pet(0, 1_499_999));
        low_power.inventory.push(item(5, 103, 1, 500));
        low_power.inventory_slot_created_at_ms[5] = 500;
        let before = low_power.clone();
        assert_eq!(
            transfer_item(
                &catalog,
                &mut low_power,
                ItemTransferKind::BagToPetBody,
                5,
                900,
            ),
            Err(ItemTransferError::PetPowerRequired)
        );
        assert_eq!(low_power, before);

        let mut wrong_gender = player();
        wrong_gender.pet = Some(pet(2, 1_500_000));
        wrong_gender.inventory.push(item(5, 102, 1, 500));
        wrong_gender.inventory_slot_created_at_ms[5] = 500;
        let before = wrong_gender.clone();
        assert_eq!(
            transfer_item(
                &catalog,
                &mut wrong_gender,
                ItemTransferKind::BagToPetBody,
                5,
                900,
            ),
            Err(ItemTransferError::WrongGender)
        );
        assert_eq!(wrong_gender, before);
    }

    #[test]
    fn full_bag_rolls_back_pet_unequip() {
        let mut player = player();
        let mut disciple = pet(0, 1_500_000);
        disciple.equipment.push(item(0, 101, 1, 100));
        disciple.equipment_slot_created_at_ms[0] = 100;
        player.pet = Some(disciple);
        player.inventory = (0..player.inventory_capacity)
            .map(|slot| item(u16::try_from(slot).unwrap(), 201, 1, slot as u64))
            .collect();
        for (slot, created_at_ms) in player.inventory_slot_created_at_ms.iter_mut().enumerate() {
            *created_at_ms = slot as u64;
        }
        let before = player.clone();

        assert_eq!(
            transfer_item(
                &catalog(),
                &mut player,
                ItemTransferKind::PetBodyToBag,
                0,
                900,
            ),
            Err(ItemTransferError::InventoryFull)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn pet_body_to_bag_moves_the_item_and_compacts_the_bag() {
        let mut player = player();
        let mut disciple = pet(0, 1_500_000);
        disciple.equipment.push(item(0, 101, 1, 100));
        disciple.equipment_slot_created_at_ms[0] = 100;
        player.pet = Some(disciple);
        player.inventory.push(item(7, 201, 1, 700));
        player.inventory_slot_created_at_ms[7] = 700;

        let outcome = transfer_item(
            &catalog(),
            &mut player,
            ItemTransferKind::PetBodyToBag,
            0,
            900,
        )
        .unwrap();

        assert!(outcome.bag_changed && outcome.pet_body_changed);
        assert!(player.pet.as_ref().unwrap().equipment.is_empty());
        assert_eq!(
            player
                .inventory
                .iter()
                .map(|item| (item.slot, item.template_id))
                .collect::<Vec<_>>(),
            [(0, ItemTemplateId(101)), (7, ItemTemplateId(201))]
        );
    }

    #[test]
    fn item_stack_limit_9999_splits_and_rejects_full_bags_without_changes() {
        let catalog = catalog();
        let mut items = Vec::new();
        let mut created = vec![0; 2];
        add_item(
            &catalog,
            &mut items,
            2,
            &mut created,
            item(0, 200, 9_999, 10),
        )
        .unwrap();
        add_item(&catalog, &mut items, 2, &mut created, item(0, 200, 1, 20)).unwrap();
        assert_eq!(
            items.iter().map(|item| item.quantity).collect::<Vec<_>>(),
            [9_999, 1]
        );
        let before = items.clone();
        let before_created = created.clone();
        assert_eq!(
            add_item(
                &catalog,
                &mut items,
                2,
                &mut created,
                item(0, 200, 9_999, 30)
            ),
            Err(ItemTransferError::InventoryFull)
        );
        assert_eq!(items, before);
        assert_eq!(created, before_created);
        let mut equipment = Vec::new();
        add_item(
            &catalog,
            &mut equipment,
            2,
            &mut created,
            item(0, 201, 2, 40),
        )
        .unwrap();
        assert_eq!(
            equipment
                .iter()
                .map(|item| item.quantity)
                .collect::<Vec<_>>(),
            [1, 1]
        );
    }

    #[test]
    fn bag_to_box_stacks_and_compacts_like_java() {
        let catalog = catalog();
        let mut player = player();
        player
            .inventory
            .extend([item(2, 200, 10, 20), item(7, 201, 1, 70)]);
        player.inventory_slot_created_at_ms[2] = 20;
        player.inventory_slot_created_at_ms[7] = 70;
        player.box_items.push(item(1, 200, 9_990, 10));
        player.box_slot_created_at_ms[1] = 10;

        transfer_item(&catalog, &mut player, ItemTransferKind::BagToBox, 2, 900).unwrap();

        let stacked: Vec<_> = player
            .box_items
            .iter()
            .filter(|item| item.template_id == ItemTemplateId(200))
            .map(|item| item.quantity)
            .collect();
        assert_eq!(stacked, [9_999, 1]);
        assert_eq!(player.inventory[0].slot, 0);
        assert_eq!(player.inventory[0].template_id, ItemTemplateId(201));
    }

    #[test]
    fn incremental_option_items_merge_their_points_instead_of_quantity() {
        let catalog = catalog();
        let mut items = Vec::new();
        let mut created_at = vec![0; 2];
        let incremental = |points, quantity, created_at_ms| ItemStack {
            slot: 0,
            template_id: ItemTemplateId(590),
            quantity,
            options: vec![ItemOption {
                option_id: 31,
                param: points,
            }],
            created_at_ms,
        };

        add_item(
            &catalog,
            &mut items,
            2,
            &mut created_at,
            incremental(1, 3, 10),
        )
        .unwrap();
        add_item(
            &catalog,
            &mut items,
            2,
            &mut created_at,
            incremental(2, 1, 20),
        )
        .unwrap();

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].quantity, 1);
        assert_eq!(items[0].options[0].param, 5);
    }

    #[test]
    fn box_item_auto_equips_only_when_target_is_empty() {
        let catalog = catalog();
        let mut player = player();
        player.box_items.push(item(4, 100, 1, 400));
        player.box_slot_created_at_ms[4] = 400;

        transfer_item(
            &catalog,
            &mut player,
            ItemTransferKind::BoxToBodyOrBag,
            4,
            900,
        )
        .unwrap();

        assert_eq!(player.equipment[2].template_id, ItemTemplateId(100));
        assert!(player.box_items.iter().all(|item| item.slot != 4));
    }
}
