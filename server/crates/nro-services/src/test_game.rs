use super::{
    BagItemSelection, GOLD_BAR_TEMPLATE_ID, ItemUseError, RandomRewardBoxOutcome, RewardRng,
    consume_selected_inventory_item, consume_selected_inventory_quantity, map_item_transfer_error,
    option, selected_item,
};
use crate::item_transfer::add_item;
use crate::mob_drops::{MobDropPlacement, MobDropSpec};
use nro_data::GameCatalog;
use nro_domain::{ItemOption, ItemStack, ItemTemplateId, MobTemplateId, PlayerSnapshot};
use std::fmt;

pub const TEST_GOKU_BOX: ItemTemplateId = ItemTemplateId(1591);
pub const TEST_GOKU_VIP_BOX: ItemTemplateId = ItemTemplateId(1592);
pub const TEST_CADIC_BOX: ItemTemplateId = ItemTemplateId(1594);
pub const TEST_GOKU_COSTUME: ItemTemplateId = ItemTemplateId(1553);
pub const TEST_GOKU_BLUE_COSTUME: ItemTemplateId = ItemTemplateId(1590);
pub const TEST_CADIC_COSTUME: ItemTemplateId = ItemTemplateId(1693);
pub const COSTUME_HIDDEN_OPTION_COUNT: usize = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TestGameConfig {
    pub enabled: bool,
    pub gems_min: i32,
    pub gems_max: i32,
    pub bar_chance_percent: u8,
    pub bars_per_drop: i32,
    pub bars_per_box: i32,
    pub stat_min_percent: i32,
    pub stat_max_percent: i32,
}

impl Default for TestGameConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            gems_min: 100,
            gems_max: 300,
            bar_chance_percent: 0,
            bars_per_drop: 1,
            bars_per_box: 1,
            stat_min_percent: 10,
            stat_max_percent: 35,
        }
    }
}

impl TestGameConfig {
    pub fn validate(self) -> Result<(), TestGameError> {
        if self.gems_min <= 0
            || self.gems_max < self.gems_min
            || self.bar_chance_percent > 100
            || !(1..=100).contains(&self.bars_per_drop)
            || !(1..=1_000_000).contains(&self.bars_per_box)
            || self.stat_min_percent <= 0
            || self.stat_max_percent < self.stat_min_percent
            || self.stat_max_percent > 100
        {
            return Err(TestGameError::InvalidConfiguration);
        }
        Ok(())
    }

    fn require_enabled(self) -> Result<(), TestGameError> {
        self.validate()?;
        if !self.enabled {
            return Err(TestGameError::Disabled);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TestGameError {
    Disabled,
    InvalidConfiguration,
    MissingGoldBars(i32),
    Item(ItemUseError),
}

impl fmt::Display for TestGameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disabled => formatter.write_str("Che do test chua bat"),
            Self::InvalidConfiguration => formatter.write_str("Cau hinh che do test khong hop le"),
            Self::MissingGoldBars(quantity) => write!(formatter, "Can them {quantity} thoi vang"),
            Self::Item(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for TestGameError {}

impl From<ItemUseError> for TestGameError {
    fn from(error: ItemUseError) -> Self {
        Self::Item(error)
    }
}

pub fn prepare_test_game_catalog(
    catalog: &mut GameCatalog,
    config: TestGameConfig,
) -> Result<(), TestGameError> {
    config.validate()?;
    if !config.enabled {
        return Ok(());
    }
    for (template_id, item_type) in [
        (ItemTemplateId(190), 9),
        (ItemTemplateId(77), 10),
        (ItemTemplateId(GOLD_BAR_TEMPLATE_ID), 27),
        (TEST_GOKU_BOX, 27),
        (TEST_GOKU_VIP_BOX, 27),
        (TEST_CADIC_BOX, 27),
        (TEST_GOKU_COSTUME, 5),
        (TEST_GOKU_BLUE_COSTUME, 5),
        (TEST_CADIC_COSTUME, 5),
    ] {
        let template = catalog
            .items
            .get(&template_id)
            .ok_or(ItemUseError::UnknownTemplate(template_id.0))?;
        if template.item_type != item_type {
            return Err(ItemUseError::InvalidState.into());
        }
        if item_type == 5
            && (template.gender != 3 || template.head < 0 || template.body < 0 || template.leg < 0)
        {
            return Err(ItemUseError::InvalidState.into());
        }
    }
    for (template_id, name) in [
        (TEST_GOKU_BOX, "Hop Goku [TEST]"),
        (TEST_GOKU_VIP_BOX, "Hop Goku VIP [TEST]"),
        (TEST_CADIC_BOX, "Hop Ca Dic [TEST]"),
    ] {
        let template = catalog
            .items
            .get_mut(&template_id)
            .ok_or(ItemUseError::InvalidState)?;
        template.name = name.to_owned();
        template.description = "Mo nhan cai trang SSJ4 vinh vien voi 10 dong an ngau nhien cuc khung. Do test khong giao dich.".to_owned();
        template.is_up_to_up = true;
    }
    Ok(())
}

#[must_use]
pub fn is_test_costume_box(template_id: ItemTemplateId) -> bool {
    matches!(
        template_id,
        TEST_GOKU_BOX | TEST_GOKU_VIP_BOX | TEST_CADIC_BOX | ItemTemplateId(1696)
    )
}

#[must_use]
pub fn roll_test_game_mob_drops(
    config: TestGameConfig,
    mob_template_id: MobTemplateId,
    seed: u64,
) -> Vec<MobDropSpec> {
    if !config.enabled || mob_template_id.0 <= 0 || config.validate().is_err() {
        return Vec::new();
    }
    let mut rng = RewardRng::new(seed ^ 0x5445_5354_4543_4F4E);
    let mut drops = vec![MobDropSpec {
        template_id: ItemTemplateId(77),
        quantity: rng.range_i32(config.gems_min, config.gems_max),
        options: Vec::new(),
        placement: MobDropPlacement::Reward,
    }];
    if config.bar_chance_percent > 0 && rng.chance(u64::from(config.bar_chance_percent), 100) {
        drops.push(MobDropSpec {
            template_id: ItemTemplateId(GOLD_BAR_TEMPLATE_ID),
            quantity: config.bars_per_drop,
            options: vec![option(73, 0)],
            placement: MobDropPlacement::Reward,
        });
    }
    drops
}

pub fn exchange_test_costume_box(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    config: TestGameConfig,
    box_template_id: ItemTemplateId,
    now_ms: u64,
) -> Result<(), TestGameError> {
    config.require_enabled()?;
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    if !is_test_costume_box(box_template_id) {
        return Err(ItemUseError::UnsupportedRewardBox(box_template_id.0).into());
    }
    let available: i64 = player
        .inventory
        .iter()
        .filter(|item| item.template_id.0 == GOLD_BAR_TEMPLATE_ID)
        .map(|item| i64::from(item.quantity))
        .sum();
    if available < i64::from(config.bars_per_box) {
        return Err(TestGameError::MissingGoldBars(
            config
                .bars_per_box
                .saturating_sub(i32::try_from(available).unwrap_or_default()),
        ));
    }
    let mut next = player.clone();
    let mut remaining = i64::from(config.bars_per_box);
    while remaining > 0 {
        let selected = selected_item(
            &next,
            BagItemSelection::Template(ItemTemplateId(GOLD_BAR_TEMPLATE_ID)),
        )?;
        let quantity = selected.quantity.min(remaining);
        let slot = usize::from(selected.slot);
        consume_selected_inventory_quantity(&mut next, slot, quantity, now_ms)?;
        remaining -= quantity;
    }
    add_item(
        catalog,
        &mut next.inventory,
        next.inventory_capacity,
        &mut next.inventory_slot_created_at_ms,
        ItemStack {
            slot: 0,
            template_id: box_template_id,
            quantity: 1,
            options: vec![option(30, 0)],
            created_at_ms: now_ms,
        },
    )
    .map_err(|error| map_item_transfer_error(&error))?;
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    *player = next;
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub struct CostumeOptionDef {
    pub option_id: i16,
    pub min: i32,
    pub max: i32,
}

pub const COSTUME_HIDDEN_OPTION_POOL: [CostumeOptionDef; 16] = [
    CostumeOptionDef {
        option_id: 101,
        min: 50,
        max: 150,
    },
    CostumeOptionDef {
        option_id: 160,
        min: 50,
        max: 150,
    },
    CostumeOptionDef {
        option_id: 100,
        min: 300,
        max: 1_000,
    },
    CostumeOptionDef {
        option_id: 95,
        min: 15,
        max: 30,
    },
    CostumeOptionDef {
        option_id: 96,
        min: 15,
        max: 30,
    },
    CostumeOptionDef {
        option_id: 14,
        min: 5,
        max: 15,
    },
    CostumeOptionDef {
        option_id: 5,
        min: 15,
        max: 30,
    },
    CostumeOptionDef {
        option_id: 236,
        min: 100,
        max: 500,
    },
    CostumeOptionDef {
        option_id: 204,
        min: 15,
        max: 30,
    },
    CostumeOptionDef {
        option_id: 47,
        min: 1_000,
        max: 20_000,
    },
    CostumeOptionDef {
        option_id: 94,
        min: 10,
        max: 30,
    },
    CostumeOptionDef {
        option_id: 108,
        min: 10,
        max: 30,
    },
    CostumeOptionDef {
        option_id: 198,
        min: 10,
        max: 30,
    },
    CostumeOptionDef {
        option_id: 199,
        min: 10,
        max: 30,
    },
    CostumeOptionDef {
        option_id: 200,
        min: 10,
        max: 30,
    },
    CostumeOptionDef {
        option_id: 97,
        min: 10,
        max: 30,
    },
];

pub fn roll_costume_hidden_options(item: &mut ItemStack, seed: u64) -> bool {
    let Some(requested) = item
        .options
        .iter()
        .find(|option| option.option_id == 210)
        .and_then(|option| usize::try_from(option.param).ok())
        .filter(|&count| count > 0 && count <= COSTUME_HIDDEN_OPTION_POOL.len())
    else {
        return false;
    };
    let mut pool = COSTUME_HIDDEN_OPTION_POOL
        .iter()
        .copied()
        .filter(|definition| {
            !item
                .options
                .iter()
                .any(|option| option.option_id == definition.option_id)
        })
        .collect::<Vec<_>>();
    if pool.len() < requested {
        return false;
    }
    item.options.retain(|opt| opt.option_id != 210);
    let mut rng =
        RewardRng::new(seed ^ u64::from(item.template_id.0.unsigned_abs()).rotate_left(23));

    for option_index in 0..requested {
        let remaining = pool.len() - option_index;
        let pick_index = option_index
            + usize::try_from(rng.next_u64() % u64::try_from(remaining).unwrap_or(1)).unwrap_or(0);
        pool.swap(option_index, pick_index);
        let def = pool[option_index];
        let param = rng.range_i32(def.min, def.max);
        item.options.push(option(def.option_id, param));
    }
    if !item.options.iter().any(|opt| opt.option_id == 30) {
        item.options.push(option(30, 0));
    }
    sort_costume_options(&mut item.options);
    true
}

#[must_use]
pub fn costume_option_priority(option_id: i16) -> (u16, i16) {
    match option_id {
        77 => (10, 0),
        103 => (20, 0),
        49 | 50 => (30, 0),
        14 | 192 => (40, 0),
        5 => (50, 0),
        204 => (60, 0),
        117 | 226 => (70, 0),
        0 => (80, 0),
        22 | 6 | 2 => (90, 0),
        23 | 7 => (100, 0),
        95 | 104 => (110, 0),
        96 => (120, 0),
        101 => (130, 0),
        160 => (140, 0),
        100 => (150, 0),
        236 => (160, 0),
        97 => (170, 0),
        94 => (180, 0),
        47 => (190, 0),
        108 => (200, 0),
        _ => (210, 0),
    }
}

pub fn sort_costume_options(options: &mut [ItemOption]) {
    options.sort_by_key(|opt| costume_option_priority(opt.option_id));
}

pub fn open_test_costume_box(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    _config: TestGameConfig,
    selection: BagItemSelection,
    now_ms: u64,
    _seed: u64,
) -> Result<RandomRewardBoxOutcome, TestGameError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let selected = selected_item(player, selection)?;
    let rewarded_template_id = match selected.template_id {
        TEST_GOKU_VIP_BOX => TEST_GOKU_BLUE_COSTUME,
        TEST_GOKU_BOX => TEST_GOKU_COSTUME,
        TEST_CADIC_BOX | ItemTemplateId(1696) => TEST_CADIC_COSTUME,
        other => return Err(ItemUseError::UnsupportedRewardBox(other.0).into()),
    };
    let source = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    let reward = catalog
        .items
        .get(&rewarded_template_id)
        .ok_or(ItemUseError::UnknownTemplate(rewarded_template_id.0))?;
    if reward.item_type != 5 || reward.gender != 3 {
        return Err(ItemUseError::InvalidState.into());
    }
    if player.power < i64::from(source.power_required) {
        return Err(ItemUseError::InsufficientPower.into());
    }
    let outcome = RandomRewardBoxOutcome {
        consumed_template_id: selected.template_id,
        rewarded_template_id,
        rewarded_quantity: 1,
        source_icon_id: source.icon_id,
        reward_icon_id: reward.icon_id,
        show_open_effect: true,
        lucky_money_points_added: 0,
        firework_points_added: 0,
    };
    let slot = usize::from(selected.slot);
    let options = vec![
        option(50, 30),
        option(77, 30),
        option(103, 30),
        option(106, 0),
        option(210, 10),
        option(30, 0),
    ];
    let mut next = player.clone();
    consume_selected_inventory_item(&mut next, slot, now_ms)?;
    let mut item = ItemStack {
        slot: 0,
        template_id: rewarded_template_id,
        quantity: 1,
        options,
        created_at_ms: now_ms,
    };
    roll_costume_hidden_options(&mut item, _seed.wrapping_add(now_ms));
    add_item(
        catalog,
        &mut next.inventory,
        next.inventory_capacity,
        &mut next.inventory_slot_created_at_ms,
        item,
    )
    .map_err(|error| map_item_transfer_error(&error))?;
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    *player = next;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{AccountId, Gender};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn config() -> TestGameConfig {
        TestGameConfig {
            enabled: true,
            bar_chance_percent: 10,
            ..TestGameConfig::default()
        }
    }

    fn catalog() -> GameCatalog {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut catalog = GameCatalog::from_nosql_dir(&root).unwrap();
        prepare_test_game_catalog(&mut catalog, config()).unwrap();
        catalog
    }

    fn player(items: &[(i16, i32)], capacity: usize) -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "tester".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
        player.inventory_capacity = capacity;
        player.inventory_slot_created_at_ms = vec![0; capacity];
        player.inventory = items
            .iter()
            .enumerate()
            .map(|(slot, &(template_id, quantity))| ItemStack {
                slot: u16::try_from(slot).unwrap(),
                template_id: ItemTemplateId(template_id),
                quantity: i64::from(quantity),
                options: vec![option(73, 0)],
                created_at_ms: 0,
            })
            .collect();
        player
    }

    #[test]
    fn test_game_is_disabled_by_default_and_catalog_overlay_is_opt_in() {
        let mut catalog = catalog();
        catalog.items.get_mut(&TEST_GOKU_BOX).unwrap().name = "original".to_owned();
        prepare_test_game_catalog(&mut catalog, TestGameConfig::default()).unwrap();
        assert_eq!(catalog.items[&TEST_GOKU_BOX].name, "original");
        assert!(
            roll_test_game_mob_drops(TestGameConfig::default(), MobTemplateId(1), 1).is_empty()
        );
        let mut player = player(&[(457, 5)], 4);
        let before = player.clone();
        assert_eq!(
            exchange_test_costume_box(
                &catalog,
                &mut player,
                TestGameConfig::default(),
                TEST_GOKU_BOX,
                100
            ),
            Err(TestGameError::Disabled)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn test_game_rejects_invalid_ranges_and_limits() {
        for invalid in [
            TestGameConfig {
                gems_min: 0,
                ..config()
            },
            TestGameConfig {
                gems_max: 1,
                ..config()
            },
            TestGameConfig {
                bar_chance_percent: 101,
                ..config()
            },
            TestGameConfig {
                bars_per_drop: 0,
                ..config()
            },
            TestGameConfig {
                bars_per_box: 0,
                ..config()
            },
            TestGameConfig {
                stat_min_percent: 0,
                ..config()
            },
            TestGameConfig {
                stat_max_percent: 101,
                ..config()
            },
            TestGameConfig {
                stat_max_percent: 1,
                ..config()
            },
        ] {
            assert_eq!(invalid.validate(), Err(TestGameError::InvalidConfiguration));
        }
    }

    #[test]
    fn test_game_farming_has_bounded_rewards_and_reachable_bar_chance() {
        let mut bar_drops = 0;
        for seed in 0..1_000 {
            let drops = roll_test_game_mob_drops(config(), MobTemplateId(1), seed);
            assert!((1..=2).contains(&drops.len()));
            assert_eq!(drops[0].template_id, ItemTemplateId(77));
            assert!((100..=300).contains(&drops[0].quantity));
            assert!(
                !drops
                    .iter()
                    .any(|drop| [76, 188, 189, 190].contains(&drop.template_id.0))
            );
            if drops.len() == 2 {
                assert_eq!(drops[1].template_id, ItemTemplateId(457));
                assert_eq!(drops[1].quantity, 1);
                bar_drops += 1;
            }
        }
        assert!((1..1_000).contains(&bar_drops));
        assert!(roll_test_game_mob_drops(config(), MobTemplateId(0), 0).is_empty());
        assert_eq!(
            roll_test_game_mob_drops(
                TestGameConfig {
                    bar_chance_percent: 0,
                    ..config()
                },
                MobTemplateId(1),
                1
            )
            .len(),
            1
        );
        assert_eq!(
            roll_test_game_mob_drops(
                TestGameConfig {
                    bar_chance_percent: 100,
                    ..config()
                },
                MobTemplateId(1),
                1
            )
            .len(),
            2
        );
    }

    #[test]
    fn test_game_default_has_zero_bar_chance_and_drops_no_gold_bars() {
        assert_eq!(TestGameConfig::default().bar_chance_percent, 0);
        let config = TestGameConfig {
            enabled: true,
            ..TestGameConfig::default()
        };
        for seed in 0..100 {
            let drops = roll_test_game_mob_drops(config, MobTemplateId(1), seed);
            assert_eq!(drops.len(), 1);
            assert_eq!(drops[0].template_id, ItemTemplateId(77));
            assert!(
                !drops
                    .iter()
                    .any(|d| d.template_id.0 == GOLD_BAR_TEMPLATE_ID)
            );
        }
    }

    #[test]
    fn test_game_exchange_consumes_exact_cost_across_stacks_and_preserves_wallet() {
        let catalog = catalog();
        let mut player = player(&[(457, 2), (457, 4)], 5);
        let before_gold = player.gold;
        let before_gems = player.gems;
        exchange_test_costume_box(
            &catalog,
            &mut player,
            TestGameConfig {
                bars_per_box: 5,
                ..config()
            },
            TEST_CADIC_BOX,
            100,
        )
        .unwrap();
        assert_eq!(
            player
                .inventory
                .iter()
                .filter(|item| item.template_id.0 == 457)
                .map(|item| item.quantity)
                .sum::<i64>(),
            1
        );
        assert_eq!(
            player
                .inventory
                .iter()
                .filter(|item| item.template_id == TEST_CADIC_BOX)
                .map(|item| item.quantity)
                .sum::<i64>(),
            1
        );
        assert_eq!((player.gold, player.gems), (before_gold, before_gems));
        player.validate().unwrap();
    }

    #[test]
    fn test_game_exchange_failure_rolls_back_every_field() {
        let catalog = catalog();
        for (items, capacity, settings) in [
            (
                vec![(457, 1)],
                2,
                TestGameConfig {
                    bars_per_box: 2,
                    ..config()
                },
            ),
            (vec![(457, 2)], 1, config()),
            (vec![(13, 1)], 2, config()),
        ] {
            let mut player = player(&items, capacity);
            let before = player.clone();
            assert!(
                exchange_test_costume_box(&catalog, &mut player, settings, TEST_GOKU_BOX, 100)
                    .is_err()
            );
            assert_eq!(player, before);
        }
    }

    #[test]
    fn test_game_final_bar_can_free_the_box_slot() {
        let catalog = catalog();
        let mut player = player(&[(457, 1)], 1);
        exchange_test_costume_box(&catalog, &mut player, config(), TEST_GOKU_BOX, 100).unwrap();
        assert_eq!(player.inventory.len(), 1);
        assert_eq!(player.inventory[0].template_id, TEST_GOKU_BOX);
    }

    #[test]
    fn test_game_box_opening_randomizes_three_permanent_stats_for_both_costumes() {
        let catalog = catalog();
        let mut values = std::collections::HashSet::new();
        for (box_id, reward_id) in [
            (TEST_GOKU_BOX, TEST_GOKU_COSTUME),
            (TEST_GOKU_VIP_BOX, TEST_GOKU_BLUE_COSTUME),
            (TEST_CADIC_BOX, TEST_CADIC_COSTUME),
        ] {
            for seed in 0..128 {
                let mut player = player(&[(box_id.0, 1)], 1);
                let outcome = open_test_costume_box(
                    &catalog,
                    &mut player,
                    config(),
                    BagItemSelection::Slot(0),
                    100,
                    seed,
                )
                .unwrap();
                assert_eq!(outcome.rewarded_template_id, reward_id);
                assert_eq!(player.inventory.len(), 1);
                let item = &player.inventory[0];
                assert_eq!(item.template_id, reward_id);
                assert_eq!(item.quantity, 1);
                assert_eq!(item.options.len(), 15);
                assert_eq!(item.options[0], option(77, 30));
                assert!(item.options.contains(&option(50, 30)));
                assert!(item.options.contains(&option(77, 30)));
                assert!(item.options.contains(&option(103, 30)));
                assert!(item.options.contains(&option(106, 0)));
                assert!(item.options.contains(&option(30, 0)));
                assert!(!item.options.iter().any(|opt| opt.option_id == 210));
                // Verify options are properly sorted according to priority
                for window in item.options.windows(2) {
                    assert!(
                        costume_option_priority(window[0].option_id)
                            <= costume_option_priority(window[1].option_id),
                        "Options should be sorted by priority: {:?} vs {:?}",
                        window[0],
                        window[1]
                    );
                }
                let hidden: Vec<_> = item
                    .options
                    .iter()
                    .filter(|opt| {
                        COSTUME_HIDDEN_OPTION_POOL
                            .iter()
                            .any(|d| d.option_id == opt.option_id)
                    })
                    .collect();
                assert_eq!(hidden.len(), 10);
                let mut seen_ids = std::collections::HashSet::new();
                for opt in &hidden {
                    assert!(
                        seen_ids.insert(opt.option_id),
                        "Duplicate option ID {}",
                        opt.option_id
                    );
                    let def = COSTUME_HIDDEN_OPTION_POOL
                        .iter()
                        .find(|d| d.option_id == opt.option_id)
                        .unwrap();
                    assert!((def.min..=def.max).contains(&opt.param));
                    values.insert((opt.option_id, opt.param));
                }
                assert!(!roll_costume_hidden_options(&mut player.inventory[0], seed));
                player.validate().unwrap();
            }
        }
        assert!(values.len() > 20);
    }

    #[test]
    fn test_game_stacked_box_full_bag_and_disabled_opening_never_consume() {
        let catalog = catalog();
        for settings in [config(), TestGameConfig::default()] {
            let mut player = player(&[(TEST_GOKU_BOX.0, 2)], 1);
            let before = player.clone();
            assert!(
                open_test_costume_box(
                    &catalog,
                    &mut player,
                    settings,
                    BagItemSelection::Slot(0),
                    100,
                    1
                )
                .is_err()
            );
            assert_eq!(player, before);
        }
    }

    #[test]
    fn test_game_missing_reward_and_wrong_selection_are_atomic() {
        let mut catalog = catalog();
        catalog.items.remove(&TEST_CADIC_COSTUME);
        for template_id in [TEST_CADIC_BOX.0, 13] {
            let mut player = player(&[(template_id, 1)], 2);
            let before = player.clone();
            assert!(
                open_test_costume_box(
                    &catalog,
                    &mut player,
                    config(),
                    BagItemSelection::Slot(0),
                    100,
                    1
                )
                .is_err()
            );
            assert_eq!(player, before);
        }
    }

    #[test]
    fn test_game_box_seed_replays_and_all_planets_can_equip_rewards() {
        let catalog = catalog();
        let mut first = player(&[(TEST_GOKU_BOX.0, 1)], 3);
        let mut second = first.clone();
        for player in [&mut first, &mut second] {
            open_test_costume_box(
                &catalog,
                player,
                config(),
                BagItemSelection::Slot(0),
                100,
                42,
            )
            .unwrap();
        }
        assert_eq!(first, second);
        for gender in [Gender::Earth, Gender::Namek, Gender::Saiyan] {
            let mut player = first.clone();
            player.gender = gender;
            crate::transfer_item(
                &catalog,
                &mut player,
                crate::ItemTransferKind::BagToBody,
                0,
                200,
            )
            .unwrap();
            assert!(
                player
                    .equipment
                    .iter()
                    .any(|item| item.template_id == TEST_GOKU_COSTUME)
            );
        }
    }

    fn hidden_costume_item() -> ItemStack {
        ItemStack {
            slot: 3,
            template_id: ItemTemplateId(1766),
            quantity: 1,
            created_at_ms: 123,
            options: vec![
                option(50, 30),
                option(77, 30),
                option(103, 30),
                option(106, 0),
                option(210, 10),
                option(30, 0),
            ],
        }
    }

    #[test]
    fn costume_hidden_options_roll_ten_distinct_stats_once_and_preserve_base_options() {
        let mut rolled_ids = std::collections::HashSet::new();
        let mut outcomes = std::collections::HashSet::new();
        for seed in 0..128 {
            let mut item = hidden_costume_item();
            let before = item.clone();
            assert!(roll_costume_hidden_options(&mut item, seed));
            assert_eq!(
                (
                    item.slot,
                    item.template_id,
                    item.quantity,
                    item.created_at_ms
                ),
                (
                    before.slot,
                    before.template_id,
                    before.quantity,
                    before.created_at_ms
                )
            );
            assert_eq!(item.options.len(), 15);
            assert!(!item.options.iter().any(|option| option.option_id == 210));
            for base in before
                .options
                .iter()
                .filter(|option| option.option_id != 210)
            {
                assert!(item.options.contains(base));
            }
            let hidden = item
                .options
                .iter()
                .filter(|option| {
                    COSTUME_HIDDEN_OPTION_POOL
                        .iter()
                        .any(|definition| definition.option_id == option.option_id)
                })
                .collect::<Vec<_>>();
            assert_eq!(hidden.len(), COSTUME_HIDDEN_OPTION_COUNT);
            let unique = hidden
                .iter()
                .map(|option| option.option_id)
                .collect::<std::collections::HashSet<_>>();
            assert_eq!(unique.len(), COSTUME_HIDDEN_OPTION_COUNT);
            rolled_ids.extend(unique);
            for option in hidden {
                let definition = COSTUME_HIDDEN_OPTION_POOL
                    .iter()
                    .find(|definition| definition.option_id == option.option_id)
                    .unwrap();
                assert!((definition.min..=definition.max).contains(&option.param));
            }
            outcomes.insert(format!("{:?}", item.options));
            let after = item.clone();
            assert!(!roll_costume_hidden_options(&mut item, seed + 1000));
            assert_eq!(item, after);
            let mut replay = before;
            assert!(roll_costume_hidden_options(&mut replay, seed));
            assert_eq!(replay, after);
        }
        assert_eq!(rolled_ids.len(), COSTUME_HIDDEN_OPTION_POOL.len());
        assert!(!rolled_ids.contains(&0));
        assert!(!rolled_ids.contains(&22));
        assert!(!rolled_ids.contains(&23));
        assert!(outcomes.len() > 100);
    }

    #[test]
    fn costume_hidden_options_allow_existing_base_stats_without_duplicate_ids() {
        let mut item = hidden_costume_item();
        item.options.push(option(14, 50));
        assert!(roll_costume_hidden_options(&mut item, 42));
        assert_eq!(item.options.len(), 16);
        assert!(item.options.contains(&option(14, 50)));
        let unique = item
            .options
            .iter()
            .map(|option| option.option_id)
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(unique.len(), item.options.len());
    }

    #[test]
    fn costume_hidden_options_reject_invalid_markers_and_exhausted_pools_without_mutation() {
        for count in [-1, 0, 20] {
            let mut item = hidden_costume_item();
            item.options
                .iter_mut()
                .find(|option| option.option_id == 210)
                .unwrap()
                .param = count;
            let before = item.clone();
            assert!(!roll_costume_hidden_options(&mut item, 42));
            assert_eq!(item, before);
        }
        let mut item = hidden_costume_item();
        item.options.extend(
            COSTUME_HIDDEN_OPTION_POOL
                .iter()
                .take(10)
                .map(|definition| option(definition.option_id, definition.min)),
        );
        let before = item.clone();
        assert!(!roll_costume_hidden_options(&mut item, 42));
        assert_eq!(item, before);
    }

    #[test]
    fn costume_hidden_options_support_custom_random_line_counts() {
        for count in [1_i32, 3, 5, 10, 15] {
            let mut item = hidden_costume_item();
            item.options
                .iter_mut()
                .find(|option| option.option_id == 210)
                .unwrap()
                .param = count;
            assert!(roll_costume_hidden_options(&mut item, 99 + count as u64));
            assert!(!item.options.iter().any(|opt| opt.option_id == 210));
            let rolled = item
                .options
                .iter()
                .filter(|opt| {
                    COSTUME_HIDDEN_OPTION_POOL
                        .iter()
                        .any(|def| def.option_id == opt.option_id)
                })
                .count();
            assert_eq!(rolled, count as usize);
        }
    }
}
