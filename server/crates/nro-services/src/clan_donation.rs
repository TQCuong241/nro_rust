use crate::item_transfer::{ItemTransferError, add_item};
use nro_data::GameCatalog;
use nro_domain::{ItemTemplateId, PlayerSnapshot};
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClanDonationOutcome {
    pub item_template_id: ItemTemplateId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClanDonationError {
    SamePlayer,
    PeaUnavailable,
    InventoryFull,
    UnknownTemplate(i16),
    InvalidState,
}

impl fmt::Display for ClanDonationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SamePlayer => formatter.write_str("Không thể tự cho đậu chính mình"),
            Self::PeaUnavailable => formatter.write_str("Không tìm thấy đậu trong rương"),
            Self::InventoryFull => formatter.write_str("Hành trang người nhận đã đầy"),
            Self::UnknownTemplate(_) => formatter.write_str("Không tìm thấy dữ liệu đậu thần"),
            Self::InvalidState => formatter.write_str("Dữ liệu quyên góp không hợp lệ"),
        }
    }
}

impl std::error::Error for ClanDonationError {}

pub fn donate_clan_pea(
    catalog: &GameCatalog,
    giver: &mut PlayerSnapshot,
    receiver: &mut PlayerSnapshot,
) -> Result<ClanDonationOutcome, ClanDonationError> {
    if giver.id == receiver.id {
        return Err(ClanDonationError::SamePlayer);
    }
    giver
        .validate()
        .map_err(|_| ClanDonationError::InvalidState)?;
    receiver
        .validate()
        .map_err(|_| ClanDonationError::InvalidState)?;
    let mut next_giver = giver.clone();
    let mut next_receiver = receiver.clone();

    let pea_index = next_giver
        .box_items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            catalog
                .items
                .get(&item.template_id)
                .filter(|template| template.item_type == 6)
                .map(|_| (index, item.slot))
        })
        .min_by_key(|(_, slot)| *slot)
        .map(|(index, _)| index)
        .ok_or(ClanDonationError::PeaUnavailable)?;
    let mut pea = next_giver.box_items[pea_index].clone();
    let source_slot = usize::from(pea.slot);
    pea.quantity = 1;
    if next_giver.box_items[pea_index].quantity > 1 {
        next_giver.box_items[pea_index].quantity -= 1;
    } else {
        next_giver.box_items.remove(pea_index);
        let created_at = next_giver
            .box_slot_created_at_ms
            .get_mut(source_slot)
            .ok_or(ClanDonationError::InvalidState)?;
        *created_at = 0;
    }
    add_item(
        catalog,
        &mut next_receiver.inventory,
        next_receiver.inventory_capacity,
        &mut next_receiver.inventory_slot_created_at_ms,
        pea.clone(),
    )
    .map_err(|error| map_transfer_error(&error))?;

    next_giver
        .validate()
        .map_err(|_| ClanDonationError::InvalidState)?;
    next_receiver
        .validate()
        .map_err(|_| ClanDonationError::InvalidState)?;
    let outcome = ClanDonationOutcome {
        item_template_id: pea.template_id,
    };
    *giver = next_giver;
    *receiver = next_receiver;
    Ok(outcome)
}

fn map_transfer_error(error: &ItemTransferError) -> ClanDonationError {
    match error {
        ItemTransferError::InventoryFull => ClanDonationError::InventoryFull,
        ItemTransferError::UnknownTemplate(template_id) => {
            ClanDonationError::UnknownTemplate(*template_id)
        }
        _ => ClanDonationError::InvalidState,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::ItemTemplate;
    use nro_domain::PlayerId;
    use nro_domain::{AccountId, Gender, ItemOption, ItemStack};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        catalog.items.insert(
            ItemTemplateId(64),
            ItemTemplate {
                id: ItemTemplateId(64),
                name: "Đậu thần cấp 6".to_owned(),
                item_type: 6,
                gender: 3,
                description: String::new(),
                level: 6,
                power_required: 0,
                icon_id: 0,
                part: -1,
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

    fn player(account: i64, name: &str) -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(account),
                name: name.to_owned(),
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

    fn pea(slot: u16, quantity: i64) -> ItemStack {
        ItemStack {
            slot,
            template_id: ItemTemplateId(64),
            quantity,
            options: vec![ItemOption {
                option_id: 2,
                param: 256,
            }],
            created_at_ms: 42,
        }
    }

    #[test]
    fn donation_moves_one_pea_from_box_to_receiver_bag() {
        let catalog = catalog();
        let mut giver = player(1, "giver");
        let mut receiver = player(2, "receiver");
        giver.box_items = vec![pea(0, 3)];
        giver.box_slot_created_at_ms[0] = 42;

        let outcome = donate_clan_pea(&catalog, &mut giver, &mut receiver).unwrap();

        assert_eq!(outcome.item_template_id, ItemTemplateId(64));
        assert_eq!(giver.box_items[0].quantity, 2);
        assert_eq!(receiver.inventory[0].template_id, ItemTemplateId(64));
        assert_eq!(receiver.inventory[0].quantity, 1);
    }

    #[test]
    fn full_receiver_bag_rolls_back_both_players() {
        let catalog = catalog();
        let mut giver = player(3, "giver3");
        let mut receiver = player(4, "receiver4");
        giver.box_items = vec![pea(0, 1)];
        giver.box_slot_created_at_ms[0] = 42;
        receiver.inventory = (0..receiver.inventory_capacity)
            .map(|slot| ItemStack {
                slot: u16::try_from(slot).unwrap(),
                template_id: ItemTemplateId(64),
                quantity: 999,
                options: vec![ItemOption {
                    option_id: i16::try_from(slot).unwrap(),
                    param: 0,
                }],
                created_at_ms: u64::try_from(slot + 1).unwrap(),
            })
            .collect();
        for (slot, created_at) in receiver.inventory_slot_created_at_ms.iter_mut().enumerate() {
            *created_at = u64::try_from(slot + 1).unwrap();
        }
        let before_giver = giver.clone();
        let before_receiver = receiver.clone();

        assert_eq!(
            donate_clan_pea(&catalog, &mut giver, &mut receiver),
            Err(ClanDonationError::InventoryFull)
        );
        assert_eq!(giver, before_giver);
        assert_eq!(receiver, before_receiver);
    }
}
