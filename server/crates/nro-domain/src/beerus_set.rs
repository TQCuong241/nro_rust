use crate::ItemStack;

pub const BEERUS_SET_OPTION_IDS: [i16; 4] = [273, 274, 275, 276];

pub fn beerus_set_piece_count(equipment: &[ItemStack]) -> u8 {
    (0..5)
        .filter(|slot| {
            equipment
                .iter()
                .find(|item| item.slot == *slot)
                .is_some_and(|item| {
                    item.options
                        .iter()
                        .any(|option| option.option_id == BEERUS_SET_OPTION_IDS[0])
                })
        })
        .count() as u8
}

pub const fn beerus_set_bonus_percent(pieces: u8) -> i16 {
    match pieces {
        5.. => 60,
        4 => 35,
        2..=3 => 20,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ItemOption, ItemTemplateId, activation_set_bonuses};

    fn piece(slot: u16) -> ItemStack {
        ItemStack {
            slot,
            template_id: ItemTemplateId(slot as i16),
            quantity: 1,
            options: BEERUS_SET_OPTION_IDS
                .into_iter()
                .map(|option_id| ItemOption {
                    option_id,
                    param: 0,
                })
                .collect(),
            created_at_ms: 0,
        }
    }

    #[test]
    fn beerus_set_uses_only_the_highest_reached_threshold() {
        for (pieces, expected) in [(0, 0), (1, 0), (2, 20), (3, 20), (4, 35), (5, 60)] {
            let equipment = (0..pieces).map(piece).collect::<Vec<_>>();
            let bonuses = activation_set_bonuses(&equipment);
            assert_eq!(bonuses.attack_percent, expected);
            assert_eq!(bonuses.critical_damage_percent, expected);
            assert_eq!(bonuses.critical_percent, 0);
            assert_eq!(bonuses.max_hp_percent, 0);
            assert_eq!(bonuses.max_mp_percent, 0);
        }
    }

    #[test]
    fn beerus_set_counts_distinct_body_slots_even_with_gaps() {
        let mut equipment = vec![piece(2), piece(4), piece(5), piece(6), piece(2)];
        let repeated_options = equipment[1].options.clone();
        equipment[0].options.extend(repeated_options);
        assert_eq!(beerus_set_piece_count(&equipment), 2);
        assert_eq!(activation_set_bonuses(&equipment).attack_percent, 20);
        equipment[1]
            .options
            .retain(|option| option.option_id != 273);
        assert_eq!(beerus_set_piece_count(&equipment), 1);
        assert_eq!(activation_set_bonuses(&equipment).attack_percent, 0);
    }

    #[test]
    fn beerus_set_does_not_count_other_sets_or_description_only_items() {
        let mut equipment = (0..5).map(piece).collect::<Vec<_>>();
        equipment[4].options = vec![ItemOption {
            option_id: 267,
            param: 0,
        }];
        equipment[3]
            .options
            .retain(|option| option.option_id != 273);
        assert_eq!(beerus_set_piece_count(&equipment), 3);
        assert_eq!(activation_set_bonuses(&equipment).attack_percent, 20);
    }
}
