use crate::item_use::RewardRng;
use crate::mob_drops::{MobDropPlacement, MobDropSpec};
use nro_data::GameCatalog;
use nro_domain::{ItemOption, ItemTemplateId, MapId, MobTemplateId, PlayerSnapshot};
use std::collections::BTreeMap;

#[path = "mob_farm_gold_progression.rs"]
mod gold_progression;
pub use gold_progression::DEFAULT_POST_FUTURE_MAP_GOLD_RANGES;

pub const CHILL_COIN_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1705);
pub const DEFAULT_CHILL_COIN_DROP_PERCENT: u8 = 10;
pub const MAX_CHILL_COINS_PER_MOB: i32 = 15;
pub const MAX_GOLD_BAR_BONUS_PERCENT: i64 = 999;

pub fn boosted_mob_gold_quantity(player: &PlayerSnapshot, quantity: i32, now_ms: u64) -> i32 {
    let bars = player
        .inventory
        .iter()
        .filter(|item| item.template_id.0 == crate::GOLD_BAR_TEMPLATE_ID)
        .fold(0_i64, |total, item| {
            total.saturating_add(i64::from(item.quantity.max(0)))
        })
        .min(MAX_GOLD_BAR_BONUS_PERCENT);
    let mut percent = 100_i64
        .saturating_add(bars)
        .saturating_add(i64::from(player.intrinsic.dropped_gold_bonus_percent()));
    let luck = player
        .equipment
        .iter()
        .flat_map(|item| &item.options)
        .filter(|option| option.option_id == 236)
        .fold(0_i64, |total, option| {
            total.saturating_add(i64::from(option.param.max(0)))
        });
    percent = percent.saturating_add(luck / 2);
    for option in player.equipment.iter().flat_map(|item| &item.options) {
        if option.option_id == 100 {
            percent = percent.saturating_add(i64::from(option.param.max(0)));
        }
    }
    if player.item_time.clover_active(now_ms)
        || player
            .inventory
            .iter()
            .any(|item| item.template_id.0 == 1635 && item.quantity > 0)
    {
        percent = percent.saturating_add(50);
    }
    let mut activation_gold = player.activation_set_bonuses().gold_drop_percent;
    if let Some(pet) = &player.pet {
        activation_gold = activation_gold.max(pet.activation_set_bonuses().gold_drop_percent);
    }
    if activation_gold > 0 {
        percent = percent.saturating_add(i64::from(activation_gold));
    }
    let boosted = i128::from(quantity.max(0))
        * i128::from(percent.max(0))
        * (100 + i128::from(player.clan_bonuses().mob_gold_percent))
        / 10_000;
    i32::try_from(boosted).unwrap_or(i32::MAX)
}

pub const CHILL_COIN_TIERS: [(i64, i32); 15] = [
    (200, 1),
    (400, 2),
    (600, 3),
    (1_000, 4),
    (5_000, 5),
    (20_000, 6),
    (50_000, 7),
    (100_000, 8),
    (250_000, 9),
    (500_000, 10),
    (1_000_000, 11),
    (2_000_000, 12),
    (5_000_000, 13),
    (49_999_999, 14),
    (i64::MAX, MAX_CHILL_COINS_PER_MOB),
];

pub const GOLD_TIERS: [(i64, i32); 19] = [
    (200, 1_000),
    (400, 1_500),
    (600, 2_000),
    (1_000, 3_000),
    (2_000, 4_000),
    (5_000, 5_000),
    (10_000, 7_500),
    (20_000, 10_000),
    (50_000, 15_000),
    (100_000, 20_000),
    (250_000, 25_000),
    (500_000, 30_000),
    (1_000_000, 40_000),
    (2_000_000, 50_000),
    (5_000_000, 60_000),
    (10_000_000, 70_000),
    (20_000_000, 80_000),
    (49_999_999, 90_000),
    (i64::MAX, 100_000),
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GoldTier {
    pub maximum_hp: i64,
    pub minimum: i32,
    pub maximum: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChillCoinTier {
    pub maximum_hp: i64,
    pub quantity: i32,
}

pub const DEFAULT_MAP_GOLD_RANGES: [(i16, i32, i32); 7] = [
    (1, 1_000, 5_000),       // Đồi hoa cúc
    (2, 1_500, 7_500),       // Thung lũng tre
    (3, 2_000, 10_000),      // Rừng nấm
    (4, 3_000, 15_000),      // Rừng xương
    (63, 25_000, 125_000),   // Trại lính Fide
    (105, 50_000, 250_000),  // Cánh đồng tuyết
    (155, 100_000, 500_000), // Hành tinh ngục tù
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MobFarmRules {
    pub gold_tiers: Vec<GoldTier>,
    pub chill_coin_tiers: Vec<ChillCoinTier>,
    pub map_gold_ranges: BTreeMap<MapId, (i32, i32)>,
}

impl Default for MobFarmRules {
    fn default() -> Self {
        Self {
            gold_tiers: GOLD_TIERS
                .into_iter()
                .map(|(maximum_hp, minimum)| GoldTier {
                    maximum_hp,
                    minimum,
                    maximum: minimum * 5,
                })
                .collect(),
            chill_coin_tiers: CHILL_COIN_TIERS
                .into_iter()
                .map(|(maximum_hp, quantity)| ChillCoinTier {
                    maximum_hp,
                    quantity,
                })
                .collect(),
            map_gold_ranges: DEFAULT_MAP_GOLD_RANGES
                .into_iter()
                .chain(DEFAULT_POST_FUTURE_MAP_GOLD_RANGES)
                .map(|(map_id, min, max)| (MapId(map_id), (min, max)))
                .collect(),
        }
    }
}

impl MobFarmRules {
    pub fn validate(&self) -> Result<(), String> {
        let mut previous_hp = 0;
        let mut previous_minimum = 0;
        let mut previous_maximum = 0;
        for tier in &self.gold_tiers {
            if tier.maximum_hp <= previous_hp
                || tier.minimum <= 0
                || tier.maximum < tier.minimum
                || tier.minimum < previous_minimum
                || tier.maximum < previous_maximum
            {
                return Err("Invalid or unordered mob farm gold tiers".to_owned());
            }
            previous_hp = tier.maximum_hp;
            previous_minimum = tier.minimum;
            previous_maximum = tier.maximum;
        }
        if previous_hp != i64::MAX {
            return Err("Gold tiers must cover all positive HP values".to_owned());
        }
        previous_hp = 0;
        let mut previous_quantity = 0;
        for tier in &self.chill_coin_tiers {
            if tier.maximum_hp <= previous_hp
                || !(1..=MAX_CHILL_COINS_PER_MOB).contains(&tier.quantity)
                || tier.quantity < previous_quantity
            {
                return Err("Invalid coin tiers; maximum is 15 coins per mob".to_owned());
            }
            previous_hp = tier.maximum_hp;
            previous_quantity = tier.quantity;
        }
        if previous_hp != i64::MAX {
            return Err("Coin tiers must cover all positive HP values".to_owned());
        }
        for (map_id, (minimum, maximum)) in &self.map_gold_ranges {
            if map_id.0 < 0 || *minimum <= 0 || maximum < minimum {
                return Err(format!("Invalid gold range for map {map_id}"));
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn gold_range(
        &self,
        catalog: &GameCatalog,
        map_id: MapId,
        mob_template_id: MobTemplateId,
    ) -> Option<(i32, i32)> {
        let average_hp = mob_farm_average_hp(catalog, map_id, mob_template_id)?;
        self.map_gold_ranges.get(&map_id).copied().or_else(|| {
            self.gold_tiers
                .iter()
                .find(|tier| average_hp <= tier.maximum_hp)
                .map(|tier| (tier.minimum, tier.maximum))
        })
    }

    #[must_use]
    pub fn roll_chill_coin_drop(
        &self,
        catalog: &GameCatalog,
        map_id: MapId,
        mob_template_id: MobTemplateId,
        chance_percent: u8,
        seed: u64,
    ) -> Option<MobDropSpec> {
        let average_hp = mob_farm_average_hp(catalog, map_id, mob_template_id)?;
        let hp_quantity = self
            .chill_coin_tiers
            .iter()
            .find(|tier| average_hp <= tier.maximum_hp)
            .map_or(1, |tier| tier.quantity);
        let map_quantity = match map_id.0 {
            150.. => 15,
            120..=149 => 13,
            100..=119 => 11,
            80..=99 => 9,
            60..=79 => 7,
            40..=59 => 5,
            20..=39 => 3,
            _ => 1,
        };
        let quantity = hp_quantity
            .max(map_quantity)
            .clamp(1, MAX_CHILL_COINS_PER_MOB);
        roll_coin_drop(catalog, quantity, chance_percent, seed)
    }
}

fn gold_range_for_hp(average_hp: i64) -> (i32, i32) {
    let minimum = GOLD_TIERS
        .iter()
        .find(|(maximum_hp, _)| average_hp <= *maximum_hp)
        .map_or(100_000, |(_, minimum)| *minimum);
    (minimum, minimum * 5)
}

fn mob_farm_average_hp(
    catalog: &GameCatalog,
    map_id: MapId,
    mob_template_id: MobTemplateId,
) -> Option<i64> {
    if mob_template_id.0 <= 0 {
        return None;
    }
    let mob = catalog.mobs.get(&mob_template_id)?;
    let (total_hp, count) = catalog
        .maps
        .get(&map_id)
        .into_iter()
        .flat_map(|map| &map.mob_spawns)
        .filter(|spawn| spawn.template_id.0 > 0 && spawn.max_hp > 0)
        .fold((0_i128, 0_i128), |(total_hp, count), spawn| {
            (total_hp + i128::from(spawn.max_hp), count + 1)
        });
    let average_hp = if count > 0 {
        i64::try_from(total_hp / count).ok()?
    } else {
        mob.hp
    };
    (average_hp > 0).then_some(average_hp)
}

#[must_use]
pub fn mob_gold_range(
    catalog: &GameCatalog,
    map_id: MapId,
    mob_template_id: MobTemplateId,
) -> Option<(i32, i32)> {
    let average_hp = mob_farm_average_hp(catalog, map_id, mob_template_id)?;
    Some(
        DEFAULT_POST_FUTURE_MAP_GOLD_RANGES
            .iter()
            .chain(DEFAULT_MAP_GOLD_RANGES.iter())
            .find_map(|&(id, minimum, maximum)| (map_id == MapId(id)).then_some((minimum, maximum)))
            .unwrap_or_else(|| gold_range_for_hp(average_hp)),
    )
}

fn chill_coin_quantity_for_hp(average_hp: i64) -> i32 {
    CHILL_COIN_TIERS
        .iter()
        .find(|(maximum_hp, _)| average_hp <= *maximum_hp)
        .map_or(MAX_CHILL_COINS_PER_MOB, |(_, quantity)| *quantity)
}

#[must_use]
pub fn roll_chill_coin_drop(
    catalog: &GameCatalog,
    map_id: MapId,
    mob_template_id: MobTemplateId,
    chance_percent: u8,
    seed: u64,
) -> Option<MobDropSpec> {
    let average_hp = mob_farm_average_hp(catalog, map_id, mob_template_id)?;
    roll_coin_drop(
        catalog,
        chill_coin_quantity_for_hp(average_hp),
        chance_percent,
        seed,
    )
}

fn roll_coin_drop(
    catalog: &GameCatalog,
    quantity: i32,
    chance_percent: u8,
    seed: u64,
) -> Option<MobDropSpec> {
    if !(1..=100).contains(&chance_percent) {
        return None;
    }
    let template = catalog.items.get(&CHILL_COIN_TEMPLATE_ID)?;
    if template.item_type != 27 || !template.is_up_to_up {
        return None;
    }
    let mut rng = RewardRng::new(seed ^ 0x4348_494C_4C43_4F49);
    rng.chance(u64::from(chance_percent), 100)
        .then(|| MobDropSpec {
            template_id: CHILL_COIN_TEMPLATE_ID,
            quantity,
            options: vec![ItemOption {
                option_id: 73,
                param: 0,
            }],
            placement: MobDropPlacement::Reward,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> GameCatalog {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        GameCatalog::from_nosql_dir(&root).unwrap()
    }

    #[test]
    fn mob_farm_actual_maps_progress_from_starting_gold_to_five_million() {
        let catalog = catalog();
        for (map_id, expected) in [
            (1, (1_000, 5_000)),
            (2, (1_500, 7_500)),
            (3, (2_000, 10_000)),
            (4, (3_000, 15_000)),
            (63, (25_000, 125_000)),
            (92, (25_000, 125_000)),
            (100, (46_000, 230_000)),
            (106, (50_000, 250_000)),
            (105, (78_000, 390_000)),
            (156, (200_000, 1_000_000)),
            (167, (158_000, 790_000)),
            (155, (430_000, 2_150_000)),
            (165, (663_000, 3_315_000)),
            (183, (1_000_000, 5_000_000)),
        ] {
            let map_id = MapId(map_id);
            let mob_id = catalog.maps[&map_id]
                .mob_spawns
                .iter()
                .find(|spawn| spawn.template_id.0 > 0)
                .unwrap()
                .template_id;
            assert_eq!(mob_gold_range(&catalog, map_id, mob_id), Some(expected));
        }
    }

    #[test]
    fn mob_farm_tiers_are_monotonic_bounded_and_inclusive() {
        let mut previous_hp = 0;
        let mut previous_minimum = 0;
        for (maximum_hp, minimum) in GOLD_TIERS {
            assert!(maximum_hp > previous_hp);
            assert!(minimum > previous_minimum);
            assert_eq!(gold_range_for_hp(previous_hp + 1), (minimum, minimum * 5));
            assert_eq!(gold_range_for_hp(maximum_hp), (minimum, minimum * 5));
            assert!((1_000..=100_000).contains(&minimum));
            assert!(minimum * 5 <= 500_000);
            previous_hp = maximum_hp;
            previous_minimum = minimum;
        }
    }

    #[test]
    fn mob_farm_actual_maps_progress_from_one_to_fifteen_coins() {
        let catalog = catalog();
        for (map_id, expected) in [
            (1, 1),
            (2, 2),
            (3, 3),
            (4, 4),
            (63, 9),
            (106, 11),
            (105, 12),
            (156, 14),
            (167, 14),
            (155, MAX_CHILL_COINS_PER_MOB),
            (165, MAX_CHILL_COINS_PER_MOB),
        ] {
            let map_id = MapId(map_id);
            for spawn in &catalog.maps[&map_id].mob_spawns {
                if spawn.template_id.0 <= 0 {
                    continue;
                }
                for seed in 0..100 {
                    let drop = roll_chill_coin_drop(&catalog, map_id, spawn.template_id, 100, seed)
                        .unwrap();
                    assert_eq!(drop.quantity, expected, "incorrect coins for map {map_id}");
                }
            }
        }
    }

    #[test]
    fn mob_farm_coin_tiers_are_monotonic_bounded_and_inclusive() {
        let mut previous_hp = 0;
        let mut previous_quantity = 0;
        for (maximum_hp, quantity) in CHILL_COIN_TIERS {
            assert!(maximum_hp > previous_hp);
            assert!(quantity > previous_quantity);
            assert_eq!(chill_coin_quantity_for_hp(previous_hp + 1), quantity);
            assert_eq!(chill_coin_quantity_for_hp(maximum_hp), quantity);
            assert!((1..=MAX_CHILL_COINS_PER_MOB).contains(&quantity));
            previous_hp = maximum_hp;
            previous_quantity = quantity;
        }
        assert_eq!(previous_quantity, MAX_CHILL_COINS_PER_MOB);
    }

    #[test]
    fn mob_farm_average_weights_spawn_counts_and_ignores_training_dummies() {
        let mut catalog = catalog();
        let map = catalog.maps.get_mut(&MapId(1)).unwrap();
        let mut weak = map.mob_spawns[0].clone();
        weak.max_hp = 200;
        let mut strong = weak.clone();
        strong.max_hp = 800;
        let mut dummy = weak.clone();
        dummy.template_id = MobTemplateId(0);
        dummy.max_hp = i64::MAX;
        map.mob_spawns = vec![weak.clone(), weak.clone(), strong.clone(), dummy.clone()];
        assert_eq!(
            mob_farm_average_hp(&catalog, MapId(1), MobTemplateId(1)).map(gold_range_for_hp),
            Some((1_500, 7_500))
        );
        assert_eq!(
            roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(1), 100, 1)
                .unwrap()
                .quantity,
            2
        );
        catalog.maps.get_mut(&MapId(1)).unwrap().mob_spawns =
            vec![weak, strong.clone(), strong.clone(), strong, dummy];
        assert_eq!(
            mob_farm_average_hp(&catalog, MapId(1), MobTemplateId(1)).map(gold_range_for_hp),
            Some((3_000, 15_000))
        );
        assert_eq!(
            roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(1), 100, 1)
                .unwrap()
                .quantity,
            4
        );
    }

    #[test]
    fn mob_farm_missing_spawns_fall_back_to_template_hp_without_dummy_rewards() {
        let catalog = catalog();
        assert_eq!(
            mob_gold_range(&catalog, MapId(-1), MobTemplateId(1)),
            Some((1_000, 5_000))
        );
        assert_eq!(
            roll_chill_coin_drop(&catalog, MapId(-1), MobTemplateId(1), 100, 1)
                .unwrap()
                .quantity,
            1
        );
        for mob_id in [MobTemplateId(0), MobTemplateId(-1), MobTemplateId(i16::MAX)] {
            assert_eq!(mob_gold_range(&catalog, MapId(1), mob_id), None);
        }
    }

    #[test]
    fn mob_farm_average_handles_large_hp_without_overflow() {
        let mut catalog = catalog();
        for spawn in &mut catalog.maps.get_mut(&MapId(1)).unwrap().mob_spawns {
            spawn.max_hp = i64::MAX;
        }
        assert_eq!(
            mob_farm_average_hp(&catalog, MapId(1), MobTemplateId(1)).map(gold_range_for_hp),
            Some((100_000, 500_000))
        );
        assert_eq!(
            roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(1), 100, 1)
                .unwrap()
                .quantity,
            MAX_CHILL_COINS_PER_MOB
        );
    }

    #[test]
    fn mob_farm_coin_chance_has_reachable_zero_and_full_endpoints() {
        let catalog = catalog();
        for seed in 0..100 {
            assert!(roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(1), 0, seed).is_none());
            let drop =
                roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(1), 100, seed).unwrap();
            assert_eq!(drop.template_id, CHILL_COIN_TEMPLATE_ID);
            assert_eq!(drop.quantity, 1);
            assert_eq!(drop.placement, MobDropPlacement::Reward);
            assert_eq!(
                drop.options,
                vec![ItemOption {
                    option_id: 73,
                    param: 0
                }]
            );
        }
        let hits: Vec<_> = (0..1_000)
            .filter(|seed| {
                roll_chill_coin_drop(
                    &catalog,
                    MapId(1),
                    MobTemplateId(1),
                    DEFAULT_CHILL_COIN_DROP_PERCENT,
                    *seed,
                )
                .is_some()
            })
            .collect();
        assert!(
            (70..=130).contains(&hits.len()),
            "unexpected coin drop count: {}",
            hits.len()
        );
        for map_id in [63, 105, 155] {
            let map_id = MapId(map_id);
            let mob_id = catalog.maps[&map_id].mob_spawns[0].template_id;
            let map_hits: Vec<_> = (0..1_000)
                .filter(|seed| {
                    roll_chill_coin_drop(
                        &catalog,
                        map_id,
                        mob_id,
                        DEFAULT_CHILL_COIN_DROP_PERCENT,
                        *seed,
                    )
                    .is_some()
                })
                .collect();
            assert_eq!(map_hits, hits, "map difficulty must not change drop chance");
        }
    }

    #[test]
    fn mob_farm_coins_reject_dummies_invalid_rates_and_missing_templates() {
        let mut catalog = catalog();
        for mob_id in [MobTemplateId(0), MobTemplateId(-1), MobTemplateId(i16::MAX)] {
            assert!(roll_chill_coin_drop(&catalog, MapId(1), mob_id, 100, 1).is_none());
        }
        assert!(roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(1), 101, 1).is_none());
        catalog
            .items
            .get_mut(&CHILL_COIN_TEMPLATE_ID)
            .unwrap()
            .item_type = 9;
        assert!(roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(1), 100, 1).is_none());
        catalog.items.remove(&CHILL_COIN_TEMPLATE_ID);
        assert!(roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(1), 100, 1).is_none());
    }

    #[test]
    fn configured_mob_farm_defaults_match_legacy_rewards() {
        let catalog = catalog();
        let rules = MobFarmRules::default();
        rules.validate().unwrap();
        for map_id in [1, 2, 3, 4, 63, 105, 155, 165] {
            let map_id = MapId(map_id);
            let mob_id = catalog.maps[&map_id]
                .mob_spawns
                .iter()
                .find(|spawn| spawn.template_id.0 > 0)
                .unwrap()
                .template_id;
            assert_eq!(
                rules.gold_range(&catalog, map_id, mob_id),
                mob_gold_range(&catalog, map_id, mob_id)
            );
            for seed in 0..100 {
                let configured = rules
                    .roll_chill_coin_drop(&catalog, map_id, mob_id, 100, seed)
                    .unwrap();
                let legacy = roll_chill_coin_drop(&catalog, map_id, mob_id, 100, seed).unwrap();
                assert_eq!(configured.quantity, legacy.quantity);
                assert_eq!(configured.template_id, legacy.template_id);
            }
        }
    }

    #[test]
    fn configured_mob_farm_uses_map_overrides_and_custom_tiers() {
        let catalog = catalog();
        let mut rules = MobFarmRules::default();
        rules.map_gold_ranges.insert(MapId(1), (10_000, 50_000));
        rules.gold_tiers[0].minimum = 1_100;
        rules.gold_tiers[0].maximum = 5_500;
        for tier in &mut rules.chill_coin_tiers {
            tier.quantity = 3;
        }
        rules.validate().unwrap();
        assert_eq!(
            rules.gold_range(&catalog, MapId(1), MobTemplateId(1)),
            Some((10_000, 50_000))
        );
        assert_eq!(
            rules.gold_range(&catalog, MapId(-1), MobTemplateId(1)),
            Some((1_100, 5_500))
        );
        assert_eq!(rules.gold_range(&catalog, MapId(1), MobTemplateId(0)), None);
        assert_eq!(
            rules
                .roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(1), 100, 1)
                .unwrap()
                .quantity,
            3
        );
        assert!(
            rules
                .roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(1), 0, 1)
                .is_none()
        );
        assert!(
            rules
                .roll_chill_coin_drop(&catalog, MapId(1), MobTemplateId(0), 100, 1)
                .is_none()
        );
    }

    #[test]
    fn configured_mob_farm_rejects_invalid_ranges_tiers_and_coin_counts() {
        let mut variants = Vec::new();
        let mut rules = MobFarmRules::default();
        rules.gold_tiers.clear();
        variants.push(rules);
        let mut rules = MobFarmRules::default();
        rules.gold_tiers[0].minimum = 0;
        variants.push(rules);
        let mut rules = MobFarmRules::default();
        rules.gold_tiers.swap(0, 1);
        variants.push(rules);
        let mut rules = MobFarmRules::default();
        rules.gold_tiers.last_mut().unwrap().maximum_hp = 1_000_000_000;
        variants.push(rules);
        for quantity in [0, MAX_CHILL_COINS_PER_MOB + 1] {
            let mut rules = MobFarmRules::default();
            rules.chill_coin_tiers.last_mut().unwrap().quantity = quantity;
            variants.push(rules);
        }
        let mut rules = MobFarmRules::default();
        rules.chill_coin_tiers.clear();
        variants.push(rules);
        let mut rules = MobFarmRules::default();
        rules.map_gold_ranges.insert(MapId(1), (5_000, 1_000));
        variants.push(rules);
        for invalid in variants {
            assert!(invalid.validate().is_err(), "{invalid:?}");
        }
    }

    #[test]
    fn configured_mob_farm_enforces_coin_cap_even_before_validation() {
        let catalog = catalog();
        let mut rules = MobFarmRules::default();
        rules.chill_coin_tiers.last_mut().unwrap().quantity = i32::MAX;
        let map_id = MapId(155);
        let mob_id = catalog.maps[&map_id].mob_spawns[0].template_id;
        assert_eq!(
            rules
                .roll_chill_coin_drop(&catalog, map_id, mob_id, 100, 1)
                .unwrap()
                .quantity,
            15
        );
    }

    include!("mob_farm_gold_progression_tests.rs");
}
