use crate::item_use::RewardRng;
use crate::mob_drops::{MobDropPlacement, MobDropSpec};
use nro_data::{GameCatalog, ItemTemplate};
use nro_domain::santa_consumables::EQUIPMENT_DROP_RATE_MULTIPLIER;
use nro_domain::{BEERUS_SET_OPTION_IDS, Gender, ItemOption, ItemTemplateId, MapId};

pub const EQUIPMENT_DROP_DENOMINATOR: u64 = 100;
pub const ACTIVATION_CHANCE_SCALE: u64 = 10_000;

#[must_use]
pub fn is_wearable_mob_drop(template: &ItemTemplate) -> bool {
    crate::item_transfer::equipment_slot(template.item_type).is_some()
}

#[must_use]
pub fn passes_equipment_drop_rate(ticket_active: bool, seed: u64) -> bool {
    // Thin the original drop result without rounding its probability or changing its options.
    ticket_active
        || RewardRng::new(seed ^ 0x4551_5549_505f_4452)
            .chance(1, u64::from(EQUIPMENT_DROP_RATE_MULTIPLIER))
}

#[must_use]
pub const fn map_equipment_activation_basis_points(level: i8) -> u64 {
    match level {
        ..=8 => ACTIVATION_CHANCE_SCALE,
        9 => 7_000,
        10 => 5_625,
        11 => 4_250,
        12 => 2_875,
        _ => 1_500,
    }
}

#[must_use]
pub const fn map_equipment_activation_options(gender: Gender) -> &'static [&'static [i16]] {
    match gender {
        Gender::Earth => &[
            &[128, 140],
            &[127, 139],
            &[129, 141],
            &[250, 253],
            &[245, 246, 247, 248],
            &[233, 234],
            &BEERUS_SET_OPTION_IDS,
        ],
        Gender::Namek => &[
            &[130, 142],
            &[131, 143],
            &[251, 254],
            &[132, 144],
            &[237, 238, 239, 240],
            &[233, 234],
            &BEERUS_SET_OPTION_IDS,
        ],
        Gender::Saiyan => &[
            &[134, 137],
            &[135, 138],
            &[133, 136],
            &[252],
            &[241, 242, 243, 244],
            &[233, 234],
            &BEERUS_SET_OPTION_IDS,
        ],
    }
}

#[must_use]
pub const fn map_equipment_levels(map_id: MapId) -> Option<(i8, i8)> {
    match map_id.0 {
        1 | 8 | 15 => Some((1, 2)),
        2 | 9 | 16 => Some((2, 3)),
        3 | 10 | 17 => Some((3, 4)),
        4 | 11 | 18 => Some((4, 5)),
        6 | 12 | 19 | 20 => Some((5, 6)),
        27..=29 | 31..=34 | 37..=38 => Some((5, 7)),
        30 | 35..=36 | 47 => Some((6, 8)),
        63..=67 => Some((7, 9)),
        68..=72 => Some((9, 11)),
        73..=77 | 92..=94 | 96..=100 | 103 => Some((11, 12)),
        78..=83 | 131..=133 | 155..=163 | 165..=167 | 172 | 174..=175 | 177 | 179..=182 => {
            Some((12, 12))
        }
        105..=110 => Some((13, 13)),
        _ => None,
    }
}

#[must_use]
pub fn map_equipment_pool(
    catalog: &GameCatalog,
    map_id: MapId,
    gender: Gender,
) -> Vec<ItemTemplateId> {
    let Some((minimum, maximum)) = map_equipment_levels(map_id) else {
        return Vec::new();
    };
    let gender = match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    };
    let mut pool: Vec<_> = catalog
        .items
        .values()
        .filter(|item| {
            matches!(item.id.0, 0..=59 | 136..=187 | 230..=281 | 555..=567)
                && (0..=4).contains(&item.item_type)
                && (minimum..=maximum).contains(&item.level)
                && (item.gender == gender || item.gender == 3)
        })
        .map(|item| item.id)
        .collect();
    pool.sort_unstable_by_key(|id| id.0);
    pool
}

pub fn roll_map_equipment_drop(
    catalog: &GameCatalog,
    map_id: MapId,
    gender: Gender,
    seed: u64,
) -> Option<MobDropSpec> {
    roll_map_equipment_drop_with_rate(catalog, map_id, gender, seed, 100)
}

pub fn roll_map_equipment_drop_with_rate(
    catalog: &GameCatalog,
    map_id: MapId,
    gender: Gender,
    seed: u64,
    item_drop_rate_percent: u16,
) -> Option<MobDropSpec> {
    roll_map_equipment_drop_with_rates(catalog, map_id, gender, seed, item_drop_rate_percent, 100)
}

pub fn roll_map_equipment_drop_with_rates(
    catalog: &GameCatalog,
    map_id: MapId,
    gender: Gender,
    seed: u64,
    item_drop_rate_percent: u16,
    activation_drop_rate_percent: u16,
) -> Option<MobDropSpec> {
    map_equipment_levels(map_id)?;
    let mut rng = RewardRng::new(seed);
    let base_equip_num = u64::from(item_drop_rate_percent);
    let equip_denom = EQUIPMENT_DROP_DENOMINATOR * 100;
    let (rolled, overflow_activation_num, overflow_activation_den) =
        if activation_drop_rate_percent == 100 {
            let hit = if item_drop_rate_percent == 100 {
                rng.chance(1, EQUIPMENT_DROP_DENOMINATOR)
            } else {
                rng.chance(base_equip_num, equip_denom)
            };
            (hit, 100_u64, 100_u64)
        } else if activation_drop_rate_percent < 100 {
            let hit = if item_drop_rate_percent == 100 {
                rng.chance(1, EQUIPMENT_DROP_DENOMINATOR)
            } else {
                rng.chance(base_equip_num, equip_denom)
            };
            (hit, u64::from(activation_drop_rate_percent), 100_u64)
        } else {
            // activation_drop_rate_percent > 100: scale drop frequency linearly across all maps,
            // and transfer any excess beyond 100% mob drop chance into the per-item activation ratio.
            let scaled_num = base_equip_num
                .saturating_mul(u64::from(activation_drop_rate_percent))
                / 100;
            if scaled_num >= equip_denom {
                (true, scaled_num, equip_denom)
            } else {
                (rng.chance(scaled_num, equip_denom), 100_u64, 100_u64)
            }
        };
    if !rolled {
        return None;
    }
    let pool = map_equipment_pool(catalog, map_id, gender);
    if pool.is_empty() {
        return None;
    }
    let index = usize::try_from(rng.range_i32(0, i32::try_from(pool.len() - 1).ok()?)).ok()?;
    let template_id = pool[index];
    let template = catalog.items.get(&template_id)?;
    let mut options = if template.level == 13 {
        divine_options(template, &mut rng)
    } else {
        let offer = catalog
            .shops
            .values()
            .flat_map(|shop| {
                shop.tabs.iter().flat_map(move |tab| {
                    tab.offers.iter().map(move |offer| (shop.id, tab.id, offer))
                })
            })
            .filter(|(_, _, offer)| offer.item_id == template_id && offer.is_sell)
            .min_by_key(|(shop_id, tab_id, _)| (*shop_id, *tab_id))?
            .2;
        offer
            .options
            .iter()
            .filter(|option| {
                matches!(
                    option.option_id,
                    0 | 6 | 7 | 14 | 21 | 22 | 23 | 27 | 28 | 47
                )
            })
            .map(|option| ItemOption {
                option_id: option.option_id,
                param: option.param,
            })
            .collect()
    };
    if options.is_empty() {
        return None;
    }
    let base_activation = map_equipment_activation_basis_points(template.level);
    let activation_chance = if activation_drop_rate_percent == 0 {
        0
    } else {
        base_activation
            .saturating_mul(overflow_activation_num)
            .checked_div(overflow_activation_den)
            .unwrap_or(ACTIVATION_CHANCE_SCALE)
            .min(ACTIVATION_CHANCE_SCALE)
    };
    if activation_chance > 0
        && (activation_chance == ACTIVATION_CHANCE_SCALE
            || rng.chance(activation_chance, ACTIVATION_CHANCE_SCALE))
    {
        let sets = map_equipment_activation_options(gender);
        let set =
            sets[usize::try_from(rng.range_i32(0, i32::try_from(sets.len() - 1).ok()?)).ok()?];
        options.extend(set.iter().map(|option_id| ItemOption {
            option_id: *option_id,
            param: 0,
        }));
    }
    randomize_equipment_stats(&mut options, &mut rng);
    options.push(ItemOption {
        option_id: 30,
        param: 0,
    });
    Some(MobDropSpec {
        template_id,
        quantity: 1,
        options,
        placement: MobDropPlacement::Reward,
    })
}

fn divine_options(template: &ItemTemplate, rng: &mut RewardRng) -> Vec<ItemOption> {
    let stat = 47_500;
    let mut options = match template.item_type {
        0 => vec![ItemOption {
            option_id: 47,
            param: 850,
        }],
        1 => vec![
            ItemOption {
                option_id: 6,
                param: stat,
            },
            ItemOption {
                option_id: 27,
                param: stat * 125 / 1_000,
            },
        ],
        2 => vec![ItemOption {
            option_id: 0,
            param: 4_400,
        }],
        3 => vec![
            ItemOption {
                option_id: 7,
                param: stat,
            },
            ItemOption {
                option_id: 28,
                param: stat * 125 / 1_000,
            },
        ],
        _ => vec![ItemOption {
            option_id: 14,
            param: 15,
        }],
    };
    options.push(ItemOption {
        option_id: 21,
        param: rng.range_i32(15, 40),
    });
    options
}

fn randomize_equipment_stats(options: &mut [ItemOption], rng: &mut RewardRng) {
    for option in options {
        if !matches!(option.option_id, 0 | 6 | 7 | 14 | 22 | 23 | 27 | 28 | 47) || option.param <= 0
        {
            continue;
        }
        if matches!(option.option_id, 22 | 23)
            && let Some(raw_stat) = option.param.checked_mul(1_000)
        {
            option.option_id = if option.option_id == 22 { 6 } else { 7 };
            option.param = raw_stat;
        }
        let base = i64::from(option.param);
        let minimum = ((base * 85 + 99) / 100).max(1) as i32;
        let maximum = (base * 115 / 100).min(i64::from(i32::MAX)) as i32;
        option.param = rng.range_i32(minimum, maximum);
    }
}

#[cfg(test)]
mod tests;
