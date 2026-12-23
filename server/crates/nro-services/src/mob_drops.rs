//! Regular `Mob.java` rewards that do not require seasonal or daily-event state.

use nro_data::GameCatalog;
use nro_domain::{
    CAPSULE_2_DROP_PER_THOUSAND, CAPSULE_2_TEMPLATE_ID, ItemOption, ItemStack, ItemTemplateId,
    LegacyItemTimeEffect, MapId, MobTemplateId, PlayerId, PlayerSnapshot, is_cold_planet_map,
};

const TASK_2_0: i32 = 4_096;
const TASK_8_1: i32 = 16_386;
const TASK_14_1: i32 = 28_674;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MobDropPlacement {
    Reward,
    Mob,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MobDropSpec {
    pub template_id: ItemTemplateId,
    pub quantity: i32,
    pub options: Vec<ItemOption>,
    pub placement: MobDropPlacement,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MobDropContext {
    pub map_id: MapId,
    pub mob_template_id: MobTemplateId,
    pub mob_index: i16,
    pub owner_id: PlayerId,
    pub account_active: bool,
    pub killed_by_pet: bool,
    pub now_ms: u64,
    pub server_entropy: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobDropOutcome {
    pub drops: Vec<MobDropSpec>,
    pub notices: Vec<&'static str>,
    pub reward_x_offset: i16,
}

#[must_use]
#[allow(clippy::too_many_lines, clippy::same_functions_in_if_condition)]
pub fn roll_mob_drops(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    context: MobDropContext,
) -> MobDropOutcome {
    roll_mob_drops_with_rate(catalog, player, context, 100)
}

#[must_use]
#[allow(clippy::too_many_lines, clippy::same_functions_in_if_condition)]
pub fn roll_mob_drops_with_rate(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    context: MobDropContext,
    item_drop_rate_percent: u16,
) -> MobDropOutcome {
    roll_mob_drops_with_rates(catalog, player, context, item_drop_rate_percent, 100)
}

#[must_use]
#[allow(clippy::too_many_lines, clippy::same_functions_in_if_condition)]
pub fn roll_mob_drops_with_rates(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    context: MobDropContext,
    item_drop_rate_percent: u16,
    activation_drop_rate_percent: u16,
) -> MobDropOutcome {
    if context.mob_template_id.0 == 0 {
        return MobDropOutcome::default();
    }

    let mut rng = DropRng::new(context);
    let mut outcome = MobDropOutcome::default();
    let task_drop = roll_task_drop(catalog, player, context, &mut rng, &mut outcome.notices);
    rng.item_drop_rate_percent = item_drop_rate_percent;
    outcome.reward_x_offset = rng.range_i16(-10, 10);

    // Note: Pure baseline mob drops (beans 18, 19, 20; shards 748..751; map 155 item 674)
    // are now managed via data/mongodb/drop_rules.json and rolled in combat runtime.

    let direct_player = !context.killed_by_pet;
    let account_active = context.account_active;
    if direct_player
        && is_cold_planet_map(context.map_id)
        && player
            .item_time
            .legacy_effect_active(LegacyItemTimeEffect::SecondaryDetector, context.now_ms)
        && rng.chance(CAPSULE_2_DROP_PER_THOUSAND, 1_000)
    {
        push_drop(
            catalog,
            &mut outcome.drops,
            CAPSULE_2_TEMPLATE_ID.0,
            1,
            Vec::new(),
            MobDropPlacement::Reward,
        );
    }
    if direct_player
        && (player.item_time.capsule_detector_active(context.now_ms)
            || (player.main_task.id, player.main_task.index) == (29, 1))
        && (rng.chance(15, 100) || (account_active && rng.chance(1, 10)))
        && (58..=65).contains(&context.mob_template_id.0)
    {
        push_drop(
            catalog,
            &mut outcome.drops,
            380,
            1,
            Vec::new(),
            MobDropPlacement::Reward,
        );
    }

    if is_instance_map(context.map_id) && rng.chance(10, 100) {
        push_drop(
            catalog,
            &mut outcome.drops,
            889,
            1,
            vec![option(86, 0)],
            MobDropPlacement::Reward,
        );
    }

    let has_clover = player.item_time.clover_active(context.now_ms)
        || player.inventory.iter().any(|it| it.template_id.0 == 1635);
    let rare_mult: u32 = if has_clover { 2 } else { 1 };

    if is_porata_map(context.map_id) {
        if rng.chance(rare_mult, 200) {
            push_drop(
                catalog,
                &mut outcome.drops,
                934,
                rng.range_i32(1, 3),
                vec![option(30, 0)],
                MobDropPlacement::Reward,
            );
        } else if rng.chance(rare_mult, 200) {
            push_drop(
                catalog,
                &mut outcome.drops,
                935,
                rng.range_i32(1, 3),
                vec![option(30, 0)],
                MobDropPlacement::Reward,
            );
        } else if rng.chance(rare_mult, 10) {
            push_drop(
                catalog,
                &mut outcome.drops,
                933,
                1,
                vec![option(31, rng.range_i32(1, 10)), option(30, 0)],
                MobDropPlacement::Reward,
            );
        }
    }

    // Note: Baseline crystal (441..447), upgrade stones (220..224), and item 861 drops
    // are unified into drop_rules.json and rolled in combat runtime.

    let master_full_god_set = has_full_god_set(catalog, &player.equipment);
    if is_cold_map(context.map_id) {
        if master_full_god_set && rng.chance(rare_mult, 400) {
            push_drop(
                catalog,
                &mut outcome.drops,
                rng.range_i16(663, 667),
                1,
                vec![option(30, 0)],
                MobDropPlacement::Reward,
            );
        }
    }

    if is_future_map(context.map_id)
        && killer_has_full_god_set(catalog, player, context.killed_by_pet)
        && (rng.chance(rare_mult, 1_000) || (account_active && rng.chance(rare_mult, 300)))
    {
        push_drop(
            catalog,
            &mut outcome.drops,
            rng.range_i16(663, 667),
            1,
            vec![option(30, 0)],
            MobDropPlacement::Reward,
        );
    }

    if direct_player
        && is_plant_planet_map(context.map_id)
        && has_time_ring(player)
        && (rng.chance(rare_mult, 1_000) || (account_active && rng.chance(rare_mult, 300)))
    {
        push_drop(
            catalog,
            &mut outcome.drops,
            rng.range_i16(1_066, 1_070),
            1,
            Vec::new(),
            MobDropPlacement::Reward,
        );
    }

    if let Some(drop) = crate::map_equipment_drops::roll_map_equipment_drop_with_rates(
        catalog,
        context.map_id,
        player.gender,
        rng.next(),
        item_drop_rate_percent,
        activation_drop_rate_percent,
    ) {
        outcome.drops.push(drop);
    }

    let ticket_active = player
        .item_time
        .legacy_effect_active(LegacyItemTimeEffect::EquipmentDropTicket, context.now_ms);
    if !ticket_active {
        outcome.drops.retain(|drop| {
            !catalog
                .items
                .get(&drop.template_id)
                .is_some_and(crate::map_equipment_drops::is_wearable_mob_drop)
                || crate::map_equipment_drops::passes_equipment_drop_rate(
                    false,
                    rng.state ^ u64::from(drop.template_id.0.unsigned_abs()).rotate_left(27),
                )
        });
    }
    if let Some(task_drop) = task_drop {
        outcome.drops.push(task_drop);
    }
    outcome
}

fn roll_task_drop(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    context: MobDropContext,
    rng: &mut DropRng,
    notices: &mut Vec<&'static str>,
) -> Option<MobDropSpec> {
    if context.killed_by_pet {
        return None;
    }
    let task = player.main_task.java_code();
    let mob_template_id = context.mob_template_id.0;
    if (1..=3).contains(&mob_template_id) && task == Some(TASK_2_0) {
        return drop_spec(catalog, 73, 1, Vec::new(), MobDropPlacement::Mob);
    }
    if (10..=12).contains(&mob_template_id) && task == Some(TASK_8_1) {
        return if rng.chance(76, 100) {
            drop_spec(catalog, 20, 1, Vec::new(), MobDropPlacement::Mob)
        } else {
            notices.push("Quái này không giữ ngọc, hãy thử đánh con khác.");
            None
        };
    }
    if (player.main_task.id, player.main_task.index) == (31, 7) && context.map_id == MapId(161) && matches!(mob_template_id, 80 | 81)
        && rng.chance(76, 100)
    {
        return drop_spec(catalog, 993, 1, Vec::new(), MobDropPlacement::Mob);
    }
    if task != Some(TASK_14_1) {
        return None;
    }

    // Java falls through these switch cases and keeps the last successful roll.
    let comic_notices: &[&'static str] = match mob_template_id {
        10 | 13 => &[
            "Con ốc mượn hồn này không giữ truyện tranh, hãy thử tìm con ốc mượn hồn khác",
            "Con heo xayda mẹ này không giữ truyện tranh, hãy thử tìm con heo xayda mẹ khác",
            "Con ốc xên này không giữ truyện tranh, hãy thử tìm con ốc xên khác",
        ],
        15 => &[
            "Con heo xayda mẹ này không giữ truyện tranh, hãy thử tìm con heo xayda mẹ khác",
            "Con ốc xên này không giữ truyện tranh, hãy thử tìm con ốc xên khác",
        ],
        14 => &["Con ốc xên này không giữ truyện tranh, hãy thử tìm con ốc xên khác"],
        _ => return None,
    };
    let mut task_drop = None;
    for notice in comic_notices {
        if let Some(drop) = roll_comic_task_drop(catalog, rng, notices, notice) {
            task_drop = Some(drop);
        }
    }
    task_drop
}

fn roll_comic_task_drop(
    catalog: &GameCatalog,
    rng: &mut DropRng,
    notices: &mut Vec<&'static str>,
    notice: &'static str,
) -> Option<MobDropSpec> {
    if rng.chance(1, 3) {
        drop_spec(catalog, 85, 1, Vec::new(), MobDropPlacement::Mob)
    } else {
        notices.push(notice);
        None
    }
}

#[must_use]
pub fn killer_has_equipped_option(
    player: &PlayerSnapshot,
    killed_by_pet: bool,
    option_id: i16,
) -> bool {
    if killed_by_pet {
        player
            .pet
            .as_ref()
            .is_some_and(|pet| has_equipped_option(&pet.equipment, option_id))
    } else {
        has_equipped_option(&player.equipment, option_id)
    }
}

fn has_equipped_option(equipment: &[ItemStack], option_id: i16) -> bool {
    equipment
        .iter()
        .flat_map(|item| &item.options)
        .any(|option| option.option_id == option_id)
}

fn killer_has_full_god_set(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    killed_by_pet: bool,
) -> bool {
    if killed_by_pet {
        player
            .pet
            .as_ref()
            .is_some_and(|pet| has_full_god_set(catalog, &pet.equipment))
    } else {
        has_full_god_set(catalog, &player.equipment)
    }
}

fn has_full_god_set(catalog: &GameCatalog, equipment: &[ItemStack]) -> bool {
    (0..5_u16).all(|slot| {
        equipment
            .iter()
            .find(|item| item.slot == slot)
            .and_then(|item| catalog.items.get(&item.template_id))
            .is_some_and(|template| template.level == 13)
    })
}

fn has_time_ring(player: &PlayerSnapshot) -> bool {
    player
        .inventory
        .iter()
        .chain(&player.box_items)
        .any(|item| item.template_id.0 == 992)
}

const fn is_cold_map(map_id: MapId) -> bool {
    is_cold_planet_map(map_id)
}

const fn is_future_map(map_id: MapId) -> bool {
    matches!(map_id.0, 92..=94 | 96..=100 | 102 | 103)
}

const fn is_plant_planet_map(map_id: MapId) -> bool {
    matches!(map_id.0, 160..=163)
}

const fn is_porata_map(map_id: MapId) -> bool {
    matches!(map_id.0, 156..=159)
}

const fn is_instance_map(map_id: MapId) -> bool {
    matches!(map_id.0, 53..=62 | 135..=138 | 141..=144 | 147..=149 | 151..=152)
}

fn option(option_id: i16, param: i32) -> ItemOption {
    ItemOption { option_id, param }
}

fn push_drop(
    catalog: &GameCatalog,
    drops: &mut Vec<MobDropSpec>,
    template_id: i16,
    quantity: i32,
    options: Vec<ItemOption>,
    placement: MobDropPlacement,
) {
    if let Some(drop) = drop_spec(catalog, template_id, quantity, options, placement) {
        drops.push(drop);
    }
}

fn drop_spec(
    catalog: &GameCatalog,
    template_id: i16,
    quantity: i32,
    options: Vec<ItemOption>,
    placement: MobDropPlacement,
) -> Option<MobDropSpec> {
    catalog
        .items
        .contains_key(&ItemTemplateId(template_id))
        .then_some(MobDropSpec {
            template_id: ItemTemplateId(template_id),
            quantity,
            options,
            placement,
        })
}

struct DropRng {
    state: u64,
    item_drop_rate_percent: u16,
}

impl DropRng {
    fn new(context: MobDropContext) -> Self {
        let seed = context.server_entropy
            ^ context.now_ms
            ^ u64::from_le_bytes(context.owner_id.0.to_le_bytes()).rotate_left(11)
            ^ u64::from(u16::from_le_bytes(context.map_id.0.to_le_bytes())).rotate_left(23)
            ^ u64::from(u16::from_le_bytes(context.mob_template_id.0.to_le_bytes()))
                .rotate_left(37)
            ^ u64::from(u16::from_le_bytes(context.mob_index.to_le_bytes())).rotate_left(49)
            ^ u64::from(context.killed_by_pet);
        Self {
            state: splitmix64(seed),
            item_drop_rate_percent: 100,
        }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        splitmix64(self.state)
    }

    fn chance(&mut self, numerator: u32, denominator: u32) -> bool {
        numerator > 0
            && denominator > 0
            && if self.item_drop_rate_percent == 100 {
                self.next() % u64::from(denominator) < u64::from(numerator)
            } else {
                self.next() % (u64::from(denominator) * 100)
                    < u64::from(numerator) * u64::from(self.item_drop_rate_percent)
            }
    }

    fn range_i16(&mut self, minimum: i16, maximum: i16) -> i16 {
        let span = i32::from(maximum) - i32::from(minimum) + 1;
        minimum + i16::try_from(self.next() % u64::try_from(span).unwrap_or(1)).unwrap_or(0)
    }

    fn range_i32(&mut self, minimum: i32, maximum: i32) -> i32 {
        let span = i64::from(maximum) - i64::from(minimum) + 1;
        minimum + i32::try_from(self.next() % u64::try_from(span).unwrap_or(1)).unwrap_or(0)
    }
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use nro_domain::Gender;
    use super::*;
    use nro_data::ItemTemplate;
    use nro_domain::{AccountId, ItemStack, PetSnapshot};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    const DROP_IDS: &[i16] = &[
        1804, 18, 19, 20, 73, 85, 220, 221, 222, 223, 224, 380, 441, 442, 443, 444, 445, 446, 447,
        555, 556, 557, 558, 559, 560, 561, 562, 563, 564, 565, 566, 567, 663, 664, 665, 666, 667,
        674, 748, 749, 750, 751, 861, 889, 933, 934, 935, 1_066, 1_067, 1_068, 1_069, 1_070,
    ];

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        for id in DROP_IDS.iter().copied().chain(1..=5) {
            catalog.items.insert(
                ItemTemplateId(id),
                ItemTemplate {
                    id: ItemTemplateId(id),
                    name: format!("item {id}"),
                    item_type: 27,
                    gender: 3,
                    description: String::new(),
                    level: if (1..=5).contains(&id) { 13 } else { 1 },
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
        }
        catalog
    }

    fn player() -> Box<PlayerSnapshot> {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "dropper".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        Box::new(repository.load_by_account(AccountId(1)).unwrap().unwrap())
    }

    fn context(map_id: i16, mob_template_id: i16, now_ms: u64) -> MobDropContext {
        MobDropContext {
            map_id: MapId(map_id),
            mob_template_id: MobTemplateId(mob_template_id),
            mob_index: 3,
            owner_id: PlayerId(1),
            account_active: false,
            killed_by_pet: false,
            now_ms,
            server_entropy: 0,
        }
    }

    #[test]
    fn capsule_two_drops_only_on_all_cold_maps_with_its_own_active_detector() {
        let catalog = catalog();
        let mut player = player();
        player.item_time.activate_legacy_effect(
            LegacyItemTimeEffect::SecondaryDetector,
            10_000,
            1_000,
        );
        let drops_capsule_two = |context| {
            roll_mob_drops(&catalog, &player, context)
                .drops
                .iter()
                .any(|drop| drop.template_id == CAPSULE_2_TEMPLATE_ID)
        };
        let mut hits = [0; 6];
        for seed in 0..10_000 {
            let mut cooler = context(110, 68, 2_000);
            cooler.server_entropy = seed;
            for (offset, hits) in hits.iter_mut().enumerate() {
                let map_id = MapId(105 + i16::try_from(offset).unwrap());
                *hits += u32::from(drops_capsule_two(MobDropContext { map_id, ..cooler }));
            }
            for map_id in [0, 92, 93, 104, 111, 155, 156] {
                assert!(!drops_capsule_two(MobDropContext {
                    map_id: MapId(map_id),
                    ..cooler
                }));
            }
            assert!(!drops_capsule_two(MobDropContext {
                now_ms: 11_000,
                ..cooler
            }));
            assert!(!drops_capsule_two(MobDropContext {
                killed_by_pet: true,
                ..cooler
            }));
            assert!(
                roll_mob_drops_with_rate(&catalog, &player, cooler, 0)
                    .drops
                    .iter()
                    .all(|drop| drop.template_id != CAPSULE_2_TEMPLATE_ID)
            );
        }
        for (offset, hits) in hits.into_iter().enumerate() {
            assert!(
                (100..=200).contains(&hits),
                "capsule2 map {} hits {hits}",
                105 + offset
            );
        }
        let mut legacy_only = player.clone();
        legacy_only.item_time = nro_domain::ItemTimeState::default();
        legacy_only.item_time.activate_capsule_detector(1_000);
        for seed in 0..1_000 {
            let mut cooler = context(110, 69, 2_000);
            cooler.server_entropy = seed;
            assert!(
                roll_mob_drops(&catalog, &legacy_only, cooler)
                    .drops
                    .iter()
                    .all(|drop| drop.template_id != CAPSULE_2_TEMPLATE_ID)
            );
        }
    }

    #[test]
    fn task_drop_is_authoritative_and_pet_kills_cannot_claim_it() {
        let mut catalog = catalog();
        catalog
            .items
            .get_mut(&ItemTemplateId(73))
            .unwrap()
            .item_type = 0;
        let mut player = player();
        player.main_task.id = 2;
        player.main_task.index = 0;

        let direct = roll_mob_drops(&catalog, &player, context(1, 1, 10));
        assert!(direct.drops.iter().any(|drop| {
            drop.template_id == ItemTemplateId(73) && drop.placement == MobDropPlacement::Mob
        }));

        let mut pet_context = context(1, 1, 10);
        pet_context.killed_by_pet = true;
        let pet = roll_mob_drops(&catalog, &player, pet_context);
        assert!(
            pet.drops
                .iter()
                .all(|drop| drop.template_id != ItemTemplateId(73))
        );
    }

    #[test]
    fn equipment_ticket_restores_map_and_fixed_drops_for_player_and_pet_until_expiry() {
        let mut catalog = catalog();
        for template_id in [555, 889] {
            let template = catalog.items.get_mut(&ItemTemplateId(template_id)).unwrap();
            template.item_type = 0;
            template.level = 13;
        }
        let normal = player();
        let mut ticket = normal.clone();
        ticket.item_time.activate_legacy_effect(
            LegacyItemTimeEffect::EquipmentDropTicket,
            1_800_000,
            1_000,
        );

        for (map_id, template_id) in [(105, 555), (53, 889)] {
            for killed_by_pet in [false, true] {
                let mut ordinary_hits = 0;
                for seed in 0..10_000 {
                    let ctx = MobDropContext {
                        killed_by_pet,
                        server_entropy: seed,
                        ..context(map_id, 1, 2_000)
                    };
                    let roll = |player, context| {
                        roll_mob_drops_with_rate(&catalog, player, context, 10_000)
                            .drops
                            .into_iter()
                            .find(|drop| drop.template_id == ItemTemplateId(template_id))
                    };
                    let old_drop = roll(&ticket, ctx).expect("the configured rate reaches 100%");
                    if let Some(normal_drop) = roll(&normal, ctx) {
                        assert_eq!(normal_drop, old_drop);
                        ordinary_hits += 1;
                    }
                    let expired_ctx = MobDropContext {
                        now_ms: 1_801_000,
                        ..ctx
                    };
                    assert_eq!(roll(&ticket, expired_ctx), roll(&normal, expired_ctx));
                }
                assert!(
                    (65..=135).contains(&ordinary_hits),
                    "map {map_id}, pet kill {killed_by_pet}, normal hits {ordinary_hits}"
                );
            }
        }
    }

    #[test]
    fn comic_task_preserves_java_switch_fallthrough_for_lizard_mother() {
        let catalog = catalog();
        let mut player = player();
        player.main_task.id = 14;
        player.main_task.index = 1;

        let drop = (0..1_000_u64).find_map(|seed| {
            roll_mob_drops(&catalog, &player, context(1, 10, seed))
                .drops
                .into_iter()
                .find(|drop| drop.template_id == ItemTemplateId(85))
        });

        assert!(
            drop.is_some(),
            "Java case 10 falls through the comic task cases"
        );
    }

    #[test]
    fn active_java_drop_table_only_emits_valid_catalog_items() {
        let catalog = catalog();
        let mut player = player();
        player.equipment = (0..5_u16)
            .map(|slot| ItemStack {
                slot,
                template_id: ItemTemplateId(i16::try_from(slot + 1).unwrap()),
                quantity: 1,
                options: Vec::new(),
                created_at_ms: 0,
            })
            .collect();
        player.box_items.push(ItemStack {
            slot: 0,
            template_id: ItemTemplateId(992),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        });

        for map_id in [1, 53, 92, 105, 155, 156, 160] {
            for seed in 0..500_u64 {
                let outcome = roll_mob_drops(
                    &catalog,
                    &player,
                    MobDropContext {
                        account_active: true,
                        ..context(map_id, 58, seed)
                    },
                );
                assert!((-10..=10).contains(&outcome.reward_x_offset));
                assert!(outcome.drops.iter().all(|drop| {
                    drop.quantity > 0 && catalog.items.contains_key(&drop.template_id)
                }));
            }
        }
    }

    #[test]
    fn active_pet_kills_use_pet_equipment_for_future_food_bonus() {
        let catalog = catalog();
        let mut player = player();
        player.pet = Some(PetSnapshot {
            type_pet: 0,
            gender: 0,
            name: "Disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 0,
            limit_power: 0,
            power: 1_000,
            potential: 0,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 0,
            base_critical: 0,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 100,
            mp: 100,
            equipment: (0..5_u16)
                .map(|slot| ItemStack {
                    slot,
                    template_id: ItemTemplateId(i16::try_from(slot + 1).unwrap()),
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: 0,
                })
                .collect(),
            equipment_capacity: 5,
            equipment_slot_created_at_ms: vec![0; 5],
            skills: Vec::new(),
        });

        let food = (0..100_000_u64).find_map(|seed| {
            let mut inactive = context(92, 58, seed);
            inactive.killed_by_pet = true;
            let inactive_has_food = roll_mob_drops(&catalog, &player, inactive)
                .drops
                .iter()
                .any(|drop| matches!(drop.template_id.0, 663..=667));
            let active = MobDropContext {
                account_active: true,
                ..inactive
            };
            roll_mob_drops(&catalog, &player, active)
                .drops
                .into_iter()
                .find(|drop| !inactive_has_food && matches!(drop.template_id.0, 663..=667))
        });

        assert!(
            food.is_some(),
            "activated pet kill should reach the Java bonus roll"
        );
    }

    #[test]
    fn porata_drop_keeps_java_quantity_and_options() {
        let catalog = catalog();
        let player = player();
        let drop = (0..10_000_u64)
            .find_map(|seed| {
                roll_mob_drops(&catalog, &player, context(156, 58, seed))
                    .drops
                    .into_iter()
                    .find(|drop| matches!(drop.template_id.0, 933..=935))
            })
            .expect("a bounded deterministic seed produces a Porata drop");

        assert!((1..=3).contains(&drop.quantity));
        assert!(drop.options.iter().any(|option| option.option_id == 30));
        if drop.template_id.0 == 933 {
            assert!(
                drop.options
                    .iter()
                    .any(|option| { option.option_id == 31 && (1..=10).contains(&option.param) })
            );
        }
    }

    #[test]
    fn activation_drop_rate_is_one_in_one_hundred_even_with_clover() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut normal = player();
        let mut clover = player();
        clover.item_time.activate_legacy_effect(
            nro_domain::LegacyItemTimeEffect::Clover,
            1_800_000,
            1_000,
        );
        for player in [&mut normal, &mut clover] {
            player.item_time.activate_legacy_effect(
                LegacyItemTimeEffect::EquipmentDropTicket,
                1_800_000,
                1_000,
            );
        }
        let mut hits = 0;
        for seed in 0..100_000 {
            let mut ctx = context(1, 1, 2_000);
            ctx.server_entropy = seed;
            let normal_drop = roll_mob_drops(&catalog, &normal, ctx);
            let clover_drop = roll_mob_drops(&catalog, &clover, ctx);
            let normal_hit = normal_drop.drops.iter().any(is_activation_option_item);
            assert_eq!(
                normal_hit,
                clover_drop.drops.iter().any(is_activation_option_item)
            );
            hits += u32::from(normal_hit);
        }
        assert!((850..=1_150).contains(&hits), "hits={hits}");
    }

    #[test]
    fn global_drop_multiplier_scales_probability_and_caps_at_certain_drop() {
        let mut base_hits = 0;
        let mut boosted_hits = 0;
        for seed in 0..100_000 {
            let mut normal = DropRng::new(context(1, 1, seed));
            let mut boosted = DropRng::new(context(1, 1, seed));
            boosted.item_drop_rate_percent = 300;
            base_hits += u32::from(normal.chance(1, 1_000));
            boosted_hits += u32::from(boosted.chance(1, 1_000));
        }
        assert!((65..=135).contains(&base_hits), "base={base_hits}");
        assert!(
            (240..=370).contains(&boosted_hits),
            "boosted={boosted_hits}"
        );
        let mut capped = DropRng::new(context(1, 1, 1));
        capped.item_drop_rate_percent = 10_000;
        assert!((0..100).all(|_| capped.chance(1, 5)));
        assert!(!capped.chance(0, 100));
        assert!(!capped.chance(1, 0));
    }

    #[test]
    fn global_drop_multiplier_preserves_quest_rolls_and_base_seed_behavior() {
        let catalog = catalog();
        let mut player = player();
        player.main_task.id = 14;
        player.main_task.index = 1;
        for seed in 0..1_000 {
            let context = context(1, 10, seed);
            let baseline = roll_mob_drops(&catalog, &player, context);
            assert_eq!(
                baseline,
                roll_mob_drops_with_rate(&catalog, &player, context, 100)
            );
            let boosted = roll_mob_drops_with_rate(&catalog, &player, context, 300);
            let quest = |outcome: &MobDropOutcome| {
                outcome
                    .drops
                    .iter()
                    .filter(|drop| drop.template_id == ItemTemplateId(85))
                    .cloned()
                    .collect::<Vec<_>>()
            };
            assert_eq!(quest(&baseline), quest(&boosted));
            assert_eq!(baseline.notices, boosted.notices);
            assert_eq!(baseline.reward_x_offset, boosted.reward_x_offset);
        }
    }

    fn is_activation_option_item(drop: &MobDropSpec) -> bool {
        [
            nro_domain::Gender::Earth,
            nro_domain::Gender::Namek,
            nro_domain::Gender::Saiyan,
        ]
        .into_iter()
        .flat_map(crate::map_equipment_drops::map_equipment_activation_options)
        .any(|activation| {
            drop.options
                .iter()
                .any(|option| option.option_id == activation[0])
        })
    }
}
