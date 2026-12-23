use crate::ContentError;
use nro_domain::{Currency, Inventory, InventoryItem, Wallet};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RewardBundle {
    pub currencies: Vec<(Currency, i64)>,
    pub items: Vec<(InventoryItem, bool, i64)>,
}

pub fn apply_reward(
    inventory: &mut Inventory,
    wallet: &mut Wallet,
    reward: &RewardBundle,
) -> Result<Vec<usize>, ContentError> {
    let mut next_inventory = inventory.clone();
    let mut next_wallet = wallet.clone();
    for &(currency, amount) in &reward.currencies {
        next_wallet.credit(currency, amount)?;
    }
    let mut slots = Vec::with_capacity(reward.items.len());
    for (item, stackable, max_stack) in &reward.items {
        slots.push(next_inventory.add(item.clone(), *stackable, *max_stack)?);
    }
    *inventory = next_inventory;
    *wallet = next_wallet;
    Ok(slots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{ItemTemplateId, Wallet};

    #[test]
    fn reward_is_atomic_when_item_delivery_fails() {
        let mut inventory = Inventory::new(0);
        let mut wallet = Wallet {
            gold: 0,
            gems: 0,
            ruby: 0,
            coupon: 0,
            event: 0,
        };
        let reward = RewardBundle {
            currencies: vec![(Currency::Gold, 100)],
            items: vec![(
                InventoryItem {
                    template_id: ItemTemplateId(1),
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: 0,
                },
                false,
                99,
            )],
        };
        assert!(apply_reward(&mut inventory, &mut wallet, &reward).is_err());
        assert_eq!(wallet.gold, 0);
    }
}
