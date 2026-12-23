use crate::item_transfer::{ItemTransferError, compact_slots};
use nro_domain::{
    DEFAULT_ITEM_STACK_LIMIT, GOOD_CHILD_TICKET_TEMPLATE_ID, ItemStack, PlayerSnapshot,
    options_equivalent,
};

pub fn merge_good_child_ticket_stacks(
    player: &mut PlayerSnapshot,
) -> Result<bool, ItemTransferError> {
    let ticket_count = |items: &[ItemStack]| {
        items
            .iter()
            .filter(|item| item.template_id == GOOD_CHILD_TICKET_TEMPLATE_ID)
            .count()
    };
    if ticket_count(&player.inventory) < 2 && ticket_count(&player.box_items) < 2 {
        return Ok(false);
    }
    player
        .validate()
        .map_err(|_| ItemTransferError::InvalidState)?;
    let mut next = player.clone();
    let bag_changed = merge_container(
        &mut next.inventory,
        next.inventory_capacity,
        &mut next.inventory_slot_created_at_ms,
    )?;
    let box_changed = merge_container(
        &mut next.box_items,
        next.box_capacity,
        &mut next.box_slot_created_at_ms,
    )?;
    if !bag_changed && !box_changed {
        return Ok(false);
    }
    next.validate()
        .map_err(|_| ItemTransferError::InvalidState)?;
    *player = next;
    Ok(true)
}

fn merge_container(
    items: &mut Vec<ItemStack>,
    capacity: usize,
    slot_times: &mut [u64],
) -> Result<bool, ItemTransferError> {
    let mut sorted = items.clone();
    sorted.sort_by_key(|item| item.slot);
    let mut merged: Vec<ItemStack> = Vec::with_capacity(sorted.len());
    let mut changed = false;
    for mut item in sorted {
        if item.template_id == GOOD_CHILD_TICKET_TEMPLATE_ID {
            for existing in merged.iter_mut().filter(|existing| {
                existing.template_id == GOOD_CHILD_TICKET_TEMPLATE_ID
                    && options_equivalent(&existing.options, &item.options)
                    && (!item.options.iter().any(|option| option.option_id == 93)
                        || (existing.created_at_ms == item.created_at_ms
                            && slot_times[usize::from(existing.slot)]
                                == slot_times[usize::from(item.slot)]))
                    && existing.quantity < DEFAULT_ITEM_STACK_LIMIT
            }) {
                let added = item
                    .quantity
                    .min(DEFAULT_ITEM_STACK_LIMIT - existing.quantity);
                if added <= 0 {
                    continue;
                }
                existing.quantity += added;
                item.quantity -= added;
                changed = true;
                if item.quantity == 0 {
                    break;
                }
            }
        }
        if item.quantity > 0 {
            merged.push(item);
        }
    }
    if changed {
        *items = merged;
        compact_slots(items, capacity, slot_times)?;
        slot_times[items.len()..].fill(0);
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{AccountId, Gender, ItemOption};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        let id = repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "ticketstack".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        repository.load_by_id(id).unwrap().unwrap()
    }

    fn ticket(slot: u16, quantity: i64) -> ItemStack {
        ItemStack {
            slot,
            template_id: GOOD_CHILD_TICKET_TEMPLATE_ID,
            quantity,
            options: Vec::new(),
            created_at_ms: 100 + u64::from(slot),
        }
    }

    #[test]
    fn good_child_tickets_merge_existing_bag_and_box_and_preserve_timestamps() {
        let mut player = player();
        player.inventory = vec![ticket(2, 1), ticket(0, 4), ticket(5, 2)];
        player.inventory[0].options.push(ItemOption {
            option_id: 73,
            param: 0,
        });
        player.inventory_slot_created_at_ms.fill(0);
        player.inventory_slot_created_at_ms[0] = 10;
        player.inventory_slot_created_at_ms[2] = 20;
        player.inventory_slot_created_at_ms[5] = 30;
        player.box_items = vec![ticket(1, 1), ticket(3, 5)];
        player.box_slot_created_at_ms[1] = 40;
        player.box_slot_created_at_ms[3] = 50;
        assert_eq!(merge_good_child_ticket_stacks(&mut player), Ok(true));
        assert_eq!(player.inventory, vec![ticket(0, 7)]);
        let mut boxed = ticket(1, 6);
        boxed.slot = 0;
        assert_eq!(player.box_items, vec![boxed]);
        assert_eq!(player.inventory_slot_created_at_ms[0], 10);
        assert_eq!(player.box_slot_created_at_ms[0], 40);
        assert!(
            player.inventory_slot_created_at_ms[1..]
                .iter()
                .all(|time| *time == 0)
        );
        assert!(
            player.box_slot_created_at_ms[1..]
                .iter()
                .all(|time| *time == 0)
        );
        let normalized = player.clone();
        assert_eq!(merge_good_child_ticket_stacks(&mut player), Ok(false));
        assert_eq!(player, normalized);
    }

    #[test]
    fn good_child_tickets_fill_9999_and_keep_overflow_and_distinct_options() {
        let mut player = player();
        let mut bound = ticket(3, 2);
        bound.options.push(ItemOption {
            option_id: 30,
            param: 0,
        });
        player.inventory = vec![ticket(0, 9_998), ticket(1, 5), bound.clone(), ticket(4, 1)];
        assert_eq!(merge_good_child_ticket_stacks(&mut player), Ok(true));
        assert_eq!(
            player
                .inventory
                .iter()
                .map(|item| item.quantity)
                .collect::<Vec<_>>(),
            [9_999, 5, 2]
        );
        assert_eq!(player.inventory[2].options, bound.options);
        assert_eq!(
            player
                .inventory
                .iter()
                .map(|item| item.quantity)
                .sum::<i64>(),
            10_006
        );
        player.validate().unwrap();
    }

    #[test]
    fn good_child_tickets_do_not_extend_time_limited_stacks() {
        let mut player = player();
        player.inventory = vec![ticket(0, 1), ticket(1, 1)];
        for item in &mut player.inventory {
            item.options.push(ItemOption {
                option_id: 93,
                param: 7,
            });
        }
        let before = player.clone();
        assert_eq!(merge_good_child_ticket_stacks(&mut player), Ok(false));
        assert_eq!(player, before);
    }

    #[test]
    fn good_child_tickets_reject_invalid_container_state_without_partial_merge() {
        for invalid in 0..5 {
            let mut player = player();
            player.inventory = vec![ticket(0, 1), ticket(1, 1)];
            player.box_items = vec![ticket(0, 1), ticket(1, 1)];
            match invalid {
                0 => player.inventory_slot_created_at_ms.clear(),
                1 => player.box_items[1].slot = u16::MAX,
                2 => player.box_items[1].quantity = 0,
                3 => player.inventory[1].slot = 0,
                _ => player.box_capacity = 1,
            }
            let before = player.clone();
            assert_eq!(
                merge_good_child_ticket_stacks(&mut player),
                Err(ItemTransferError::InvalidState)
            );
            assert_eq!(player, before);
        }
    }

    #[test]
    fn good_child_tickets_leave_unrelated_items_unchanged() {
        let mut player = player();
        let unrelated = player.inventory.clone();
        player.inventory.extend([ticket(6, 1), ticket(7, 4)]);
        assert_eq!(merge_good_child_ticket_stacks(&mut player), Ok(true));
        for original in unrelated {
            let current = player
                .inventory
                .iter()
                .find(|item| item.template_id == original.template_id)
                .unwrap();
            assert_eq!(current.quantity, original.quantity);
            assert_eq!(current.options, original.options);
            assert_eq!(current.created_at_ms, original.created_at_ms);
        }
        assert_eq!(player.inventory.last().unwrap().quantity, 5);
    }
}
