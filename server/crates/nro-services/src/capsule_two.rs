use super::*;
use nro_domain::{CAPSULE_2_BUFF_IDS, CAPSULE_2_CRYSTALS, CAPSULE_2_MAX_GOLD, CAPSULE_2_MIN_GOLD};

pub(super) fn roll_crystal(rng: &mut RewardRng) -> Result<(i16, Vec<ItemOption>), ItemUseError> {
    let index = usize::try_from(rng.range_i32(0, 2)).map_err(|_| ItemUseError::InvalidState)?;
    let (template_id, option_id, param) = CAPSULE_2_CRYSTALS[index];
    Ok((template_id, vec![option(option_id, param)]))
}

pub(super) fn open(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
    seed: u64,
) -> Result<MysteriousCapsuleOutcome, ItemUseError> {
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    let source = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(source.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    if next.inventory.len() >= next.inventory_capacity {
        return Err(ItemUseError::InventoryFull);
    }

    let mut rng = RewardRng::new(seed);
    let branch = rng.range_i32(0, 99);
    let (rewarded_template_id, gold_rewarded, reward_icon_id, options) = if branch < 50 {
        let gold = i64::from(rng.range_i32(CAPSULE_2_MIN_GOLD, CAPSULE_2_MAX_GOLD));
        next.gold = next
            .gold
            .checked_add(gold)
            .filter(|total| *total <= Wallet::GOLD_LIMIT)
            .ok_or(ItemUseError::GoldLimitReached)?;
        (None, gold, 930, Vec::new())
    } else {
        let (template_id, options) = if branch < 90 {
            let template_id = rng.pick(&CAPSULE_2_BUFF_IDS);
            (template_id, vec![option(73, 0)])
        } else {
            roll_crystal(&mut rng)?
        };
        let template_id = ItemTemplateId(template_id);
        let reward = catalog
            .items
            .get(&template_id)
            .ok_or(ItemUseError::UnknownTemplate(template_id.0))?;
        (Some(template_id), 0, reward.icon_id, options)
    };

    consume_selected_inventory_item(&mut next, usize::from(selected.slot), now_ms)?;
    if let Some(template_id) = rewarded_template_id {
        add_item(
            catalog,
            &mut next.inventory,
            next.inventory_capacity,
            &mut next.inventory_slot_created_at_ms,
            ItemStack {
                slot: 0,
                template_id,
                quantity: 1,
                options,
                created_at_ms: now_ms,
            },
        )
        .map_err(|error| map_item_transfer_error(&error))?;
    }
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    let outcome = MysteriousCapsuleOutcome {
        consumed_template_id: selected.template_id,
        rewarded_template_id,
        gold_rewarded,
        source_icon_id: source.icon_id,
        reward_icon_id,
    };
    *player = next;
    Ok(outcome)
}
