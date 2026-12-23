use nro_data::ItemTemplate;
use nro_domain::{InventoryItem, ItemOption, ItemStack, PlayerSnapshot};

pub(super) fn deliver_shop_bag_item(
    player: &mut PlayerSnapshot,
    mut incoming: InventoryItem,
    template: &ItemTemplate,
) -> Result<(), String> {
    incoming.validate().map_err(|error| error.to_string())?;
    player
        .validate_item_credit(incoming.template_id, incoming.quantity)
        .map_err(|error| error.to_string())?;
    if player.inventory_slot_created_at_ms.len() != player.inventory_capacity {
        return Err("Dữ liệu hành trang không hợp lệ".to_owned());
    }
    let mut next_items = player.inventory.clone();
    let mut next_created_at = player.inventory_slot_created_at_ms.clone();
    next_items.sort_by_key(|item| item.slot);
    if incoming.options.is_empty() {
        incoming.options.push(ItemOption {
            option_id: 73,
            param: 0,
        });
    }
    if let Some(incremental) = incoming
        .options
        .iter()
        .find(|option| matches!(option.option_id, 1 | 31))
        && let Some(existing) = next_items
            .iter_mut()
            .find(|item| item.template_id == incoming.template_id)
    {
        for option in &mut existing.options {
            if option.option_id == incremental.option_id {
                option.param = option.param.wrapping_add(incremental.param);
            }
        }
        player.inventory = next_items;
        return Ok(());
    }
    let max_stack = nro_domain::item_stack_limit(incoming.template_id);
    if template.is_up_to_up {
        for existing in &mut next_items {
            if existing.template_id != incoming.template_id
                || (existing.options != incoming.options
                    && incoming.template_id.0 != 2074
                    && template.item_type != 14)
                || existing.quantity >= max_stack
            {
                continue;
            }
            if existing.quantity < max_stack {
                let added = incoming.quantity.min(max_stack - existing.quantity);
                existing.quantity += added;
                incoming.quantity -= added;
                if incoming.quantity == 0 {
                    player.inventory = next_items;
                    return Ok(());
                }
            }
        }
    }
    while incoming.quantity > 0 {
        let slot = (0..player.inventory_capacity)
            .find(|slot| {
                !next_items
                    .iter()
                    .any(|item| usize::from(item.slot) == *slot)
            })
            .ok_or_else(|| "Hành trang đã đầy".to_owned())?;
        let slot_id = u16::try_from(slot).map_err(|_| "Ô hành trang không hợp lệ".to_owned())?;
        let quantity = if template.is_up_to_up {
            incoming.quantity.min(max_stack)
        } else {
            1
        };
        next_created_at[slot] = incoming.created_at_ms;
        next_items.push(ItemStack {
            slot: slot_id,
            template_id: incoming.template_id,
            quantity,
            options: incoming.options.clone(),
            created_at_ms: incoming.created_at_ms,
        });
        incoming.quantity -= quantity;
    }
    player.inventory = next_items;
    player.inventory_slot_created_at_ms = next_created_at;
    Ok(())
}

pub(super) fn compact_shop_bag(player: &mut PlayerSnapshot) {
    loop {
        let first = (0..player.inventory_capacity).find(|slot| {
            !player
                .inventory
                .iter()
                .any(|item| usize::from(item.slot) == *slot)
        });
        let last = player
            .inventory
            .iter()
            .enumerate()
            .max_by_key(|(_, item)| item.slot);
        let (Some(first), Some((position, last))) = (first, last) else {
            break;
        };
        let last_slot = usize::from(last.slot);
        if first >= last_slot {
            break;
        }
        let previous = player.inventory[position].clone();
        player.inventory[position].slot = u16::try_from(first).expect("existing bag slot fits u16");
        player
            .point_state
            .observe_training_armor_item_change(&previous, &player.inventory[position]);
        player.inventory_slot_created_at_ms.swap(first, last_slot);
    }
    player.inventory.sort_by_key(|item| item.slot);
}
