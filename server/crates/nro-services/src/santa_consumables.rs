use super::*;
use nro_domain::TrainingArmorLocation;
use nro_domain::santa_consumables::{
    CRYSTAL_CAPSULE_CHANCE_PERCENT, CRYSTAL_CAPSULE_TEMPLATE_ID, TRAINING_ARMOR_CHARGE_MINUTES,
    TRAINING_ARMOR_CHARGE_TEMPLATE_ID,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SantaConsumableOutcome {
    Crystal(Option<ItemTemplateId>),
    TrainingArmorMinutes(i32, TrainingArmorLocation),
}

pub fn use_santa_consumable(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
    seed: u64,
) -> Result<SantaConsumableOutcome, ItemUseError> {
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?;
    let (template_id, slot) = (selected.template_id, usize::from(selected.slot));
    let template = catalog
        .items
        .get(&template_id)
        .ok_or(ItemUseError::UnknownTemplate(template_id.0))?;
    if i64::from(template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    consume_selected_inventory_item(&mut next, slot, now_ms)?;

    let outcome = match template_id {
        CRYSTAL_CAPSULE_TEMPLATE_ID => {
            let mut rng = RewardRng::new(seed);
            if rng.range_i32(0, 99) < CRYSTAL_CAPSULE_CHANCE_PERCENT {
                let (reward_id, options) = capsule_two::roll_crystal(&mut rng)?;
                let template_id = ItemTemplateId(reward_id);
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
                SantaConsumableOutcome::Crystal(Some(template_id))
            } else {
                SantaConsumableOutcome::Crystal(None)
            }
        }
        TRAINING_ARMOR_CHARGE_TEMPLATE_ID => {
            let (added, location) = next
                .extend_training_armor(TRAINING_ARMOR_CHARGE_MINUTES, now_ms)
                .ok_or(ItemUseError::TrainingArmorUnavailable)?;
            if added == 0 {
                return Err(ItemUseError::TrainingArmorTimeLimit);
            }
            SantaConsumableOutcome::TrainingArmorMinutes(added, location)
        }
        _ => return Err(ItemUseError::UnsupportedItemType(template.item_type)),
    };

    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    *player = next;
    Ok(outcome)
}
