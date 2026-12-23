use crate::{ItemOption, ItemStack, ItemTemplateId, PlayerSnapshot};

pub const TRAINING_ARMOR_4_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1799);
pub const TRAINING_ARMOR_5_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1802);
pub const TRAINING_ARMOR_4_ICON_ID: i16 = 22_803;
pub const TRAINING_ARMOR_5_ICON_ID: i16 = 22_804;
pub const MAX_TRAINING_ARMOR_MINUTES: i32 = 1_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrainingArmorLocation {
    Body,
    Bag,
    Box,
}

pub(crate) fn training_armor_percent(template_id: ItemTemplateId) -> i16 {
    match template_id.0 {
        529 | 534 => 10,
        530 | 535 => 20,
        531 | 536 => 30,
        1799 | 1802 | 1832 => 40,
        _ => 0,
    }
}

pub(crate) fn training_armor_bonus_percent(template_id: ItemTemplateId) -> i16 {
    if template_id.0==1832 {return 60;}
    if template_id == TRAINING_ARMOR_5_TEMPLATE_ID {
        50
    } else {
        training_armor_percent(template_id)
    }
}

fn decrement_training_armor(
    items: &mut [ItemStack],
    mut changed: impl FnMut(&ItemStack, &ItemStack),
) {
    for slot in 0..items.len() {
        let Some(item) = items.iter_mut().find(|item| usize::from(item.slot) == slot) else {
            break;
        };
        if training_armor_percent(item.template_id) == 0 {
            continue;
        }
        let previous = item.clone();
        for option in &mut item.options {
            if option.option_id == 9 && option.param > 0 {
                option.param -= 1;
            }
        }
        changed(&previous, item);
    }
}

fn extend_armor_minutes(armor: &mut ItemStack, minutes: i32) -> i32 {
    if let Some(time) = armor
        .options
        .iter_mut()
        .find(|option| option.option_id == 9)
    {
        let current = time.param.max(0);
        let added = minutes.clamp(0, (MAX_TRAINING_ARMOR_MINUTES - current).max(0));
        if added > 0 {
            time.param = current + added;
        }
        added
    } else {
        let added = minutes.clamp(0, MAX_TRAINING_ARMOR_MINUTES);
        armor.options.push(ItemOption {
            option_id: 9,
            param: added,
        });
        added
    }
}

impl PlayerSnapshot {
    pub fn extend_training_armor(
        &mut self,
        minutes: i32,
        now_ms: u64,
    ) -> Option<(i32, TrainingArmorLocation)> {
        let (added, location) = if let Some(armor) = self
            .equipment
            .iter_mut()
            .find(|item| item.slot == 6 && training_armor_percent(item.template_id) != 0)
        {
            (
                extend_armor_minutes(armor, minutes),
                TrainingArmorLocation::Body,
            )
        } else {
            self.refresh_derived_vitals_at(now_ms);
            let (armor, location) = self
                .inventory
                .iter_mut()
                .map(|item| (item, TrainingArmorLocation::Bag))
                .chain(
                    self.box_items
                        .iter_mut()
                        .map(|item| (item, TrainingArmorLocation::Box)),
                )
                .find(|(item, _)| {
                    training_armor_percent(item.template_id) != 0
                        && item
                            .options
                            .iter()
                            .any(|option| option.option_id == 9 && option.param > 0)
                        && self.point_state.matches_active_training_armor(item)
                })?;
            let previous = armor.clone();
            let added = extend_armor_minutes(armor, minutes);
            self.point_state
                .observe_training_armor_item_change(&previous, armor);
            (added, location)
        };
        self.refresh_derived_vitals_at(now_ms);
        Some((added, location))
    }

    pub fn charge_training_armor_after_attack(&mut self, now_ms: u64) -> bool {
        if !self.skills.iter().any(|skill| {
            matches!(skill.template_id.0, 0..=5 | 9..=11 | 17 | 20)
                && skill.last_used_at_ms != 0
                && skill.last_used_at_ms <= now_ms
                && now_ms - skill.last_used_at_ms < 30_000
        }) {
            return false;
        }
        let Some(armor) = self.equipment.iter_mut().find(|item| item.slot == 6) else {
            return false;
        };
        if training_armor_percent(armor.template_id) == 0 {
            return false;
        }
        let Some(time) = armor
            .options
            .iter_mut()
            .find(|option| option.option_id == 9)
        else {
            return false;
        };
        if !(0..MAX_TRAINING_ARMOR_MINUTES).contains(&time.param) {
            return false;
        }
        time.param += 1;
        self.refresh_derived_vitals_at(now_ms);
        true
    }

    pub fn sweep_training_armor(&mut self) {
        let points = &mut self.point_state;
        decrement_training_armor(&mut self.inventory, |previous, changed| {
            points.observe_training_armor_item_change(previous, changed);
        });
        decrement_training_armor(&mut self.box_items, |previous, changed| {
            points.observe_training_armor_item_change(previous, changed);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ItemOption, ItemTemplateId};

    fn armor(slot: u16, template_id: i16, times: &[i32]) -> ItemStack {
        ItemStack {
            slot,
            template_id: ItemTemplateId(template_id),
            quantity: 1,
            options: times
                .iter()
                .map(|param| ItemOption {
                    option_id: 9,
                    param: *param,
                })
                .collect(),
            created_at_ms: 0,
        }
    }

    #[test]
    fn training_armor_sweep_decrements_all_positive_time_options_for_exact_java_item_set() {
        let mut items = [529, 534, 530, 535, 531, 536, 999]
            .into_iter()
            .enumerate()
            .map(|(slot, template)| armor(u16::try_from(slot).unwrap(), template, &[1, 0, -1, 2]))
            .collect::<Vec<_>>();
        items[0].options.push(ItemOption {
            option_id: 49,
            param: 100,
        });
        decrement_training_armor(&mut items, |_, _| {});
        for item in &items[..6] {
            assert_eq!(
                item.options[..4]
                    .iter()
                    .map(|option| option.param)
                    .collect::<Vec<_>>(),
                [0, 0, -1, 1]
            );
        }
        assert_eq!(items[0].options[4].param, 100);
        assert_eq!(
            items[6]
                .options
                .iter()
                .map(|option| option.param)
                .collect::<Vec<_>>(),
            [1, 0, -1, 2]
        );
    }

    #[test]
    fn training_armor_sweep_stops_at_first_empty_slot_before_bag_sorting() {
        let mut items = vec![armor(2, 529, &[7]), armor(0, 534, &[5])];
        decrement_training_armor(&mut items, |_, _| {});
        assert_eq!(items[0].options[0].param, 7);
        assert_eq!(items[1].options[0].param, 4);
        let mut empty = Vec::new();
        decrement_training_armor(&mut empty, |_, _| panic!("empty bag cannot change an item"));
    }

    #[test]
    fn training_armor_four_has_forty_percent_and_expires_without_underflow() {
        assert_eq!(training_armor_percent(TRAINING_ARMOR_4_TEMPLATE_ID), 40);
        let mut items = vec![armor(0, TRAINING_ARMOR_4_TEMPLATE_ID.0, &[2, 0])];
        decrement_training_armor(&mut items, |_, _| {});
        assert_eq!(items[0].options[0].param, 1);
        decrement_training_armor(&mut items, |_, _| {});
        assert_eq!(items[0].options[0].param, 0);
        assert_eq!(items[0].options[1].param, 0);
    }

    #[test]
    fn training_armor_five_has_separate_penalty_bonus_and_expiration() {
        assert_eq!(training_armor_percent(TRAINING_ARMOR_5_TEMPLATE_ID), 40);
        assert_eq!(
            training_armor_bonus_percent(TRAINING_ARMOR_5_TEMPLATE_ID),
            50
        );
        for (template_id, expected) in [(529, 10), (530, 20), (531, 30), (1799, 40)] {
            assert_eq!(
                training_armor_bonus_percent(ItemTemplateId(template_id)),
                expected
            );
        }
        let mut items = vec![armor(0, TRAINING_ARMOR_5_TEMPLATE_ID.0, &[1, 0])];
        decrement_training_armor(&mut items, |_, _| {});
        decrement_training_armor(&mut items, |_, _| {});
        assert_eq!(
            items[0].options,
            armor(0, TRAINING_ARMOR_5_TEMPLATE_ID.0, &[0, 0]).options
        );
    }
}
