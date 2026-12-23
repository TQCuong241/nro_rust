use crate::{
    ServiceError,
    item_transfer::{add_item, compact_slots},
    task_packets::{TaskProgressUpdate, advance_pick_item_task},
};
use nro_data::GameCatalog;
use nro_domain::PlayerSnapshot;
use nro_protocol::{Message, MessageWriter};
use nro_world::MapItem;
use std::fmt;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MapItemPickupOutcome {
    pub player_update: MapItemPlayerUpdate,
    pub task_update: TaskProgressUpdate,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MapItemPlayerUpdate {
    #[default]
    None,
    Bag,
    Currency,
    Vitals,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MapItemPickupError {
    UnknownTemplate(i16),
    TemplateMismatch,
    InventoryFull,
    GoldLimit,
    RequiredItemMissing(i16),
    SpecialItemUnsupported(i16),
    InvalidState,
}

impl fmt::Display for MapItemPickupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTemplate(template_id) => {
                write!(formatter, "Không tìm thấy dữ liệu vật phẩm {template_id}")
            }
            Self::TemplateMismatch => {
                formatter.write_str("Dữ liệu vật phẩm trên bản đồ không khớp với danh mục")
            }
            Self::InventoryFull => formatter.write_str("Hành trang đã đầy"),
            Self::GoldLimit => formatter.write_str("Số vàng sẽ vượt quá giới hạn cho phép"),
            Self::RequiredItemMissing(template_id) => {
                write!(formatter, "Thiếu vật phẩm cần thiết {template_id}")
            }
            Self::SpecialItemUnsupported(template_id) => {
                write!(
                    formatter,
                    "Vật phẩm đặc biệt trên bản đồ {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::InvalidState => formatter.write_str("Dữ liệu hành trang không hợp lệ"),
        }
    }
}

impl std::error::Error for MapItemPickupError {}

pub fn deliver_map_item(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    item: &MapItem,
    now_ms: u64,
) -> Result<MapItemPickupOutcome, MapItemPickupError> {
    player
        .validate()
        .map_err(|_| MapItemPickupError::InvalidState)?;
    if item.quantity <= 0 {
        return Err(MapItemPickupError::InvalidState);
    }
    let template = catalog
        .items
        .get(&item.template_id)
        .ok_or(MapItemPickupError::UnknownTemplate(item.template_id.0))?;
    if template.item_type != item.item_type
        && item.item_type != 0
        && item.template_name != "Vật phẩm"
        && template.name != item.template_name
    {
        return Err(MapItemPickupError::TemplateMismatch);
    }
    if is_special_map_item(item) {
        return Err(MapItemPickupError::SpecialItemUnsupported(
            item.template_id.0,
        ));
    }

    let mut next = player.clone();
    let outcome = apply_map_item(catalog, &mut next, item, now_ms)?;

    next.validate()
        .map_err(|_| MapItemPickupError::InvalidState)?;
    *player = next;
    Ok(outcome)
}

fn apply_map_item(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    item: &MapItem,
    now_ms: u64,
) -> Result<MapItemPickupOutcome, MapItemPickupError> {
    let outcome = match item.item_type {
        9 => {
            let base_gold = i64::from(item.quantity);
            let mut bonus = i64::from(player.intrinsic.dropped_gold_bonus_percent().max(0));
            let equip_gold_bonus: i64 = player
                .equipment
                .iter()
                .flat_map(|item| &item.options)
                .filter(|opt| opt.option_id == 100)
                .map(|opt| i64::from(opt.param))
                .sum();
            bonus = bonus.saturating_add(equip_gold_bonus);
            let awarded_gold = base_gold.saturating_add(base_gold.saturating_mul(bonus) / 100);
            player.gold = player
                .gold
                .checked_add(awarded_gold)
                .ok_or(MapItemPickupError::GoldLimit)?;
            if player.gold > nro_domain::MAX_GAME_VALUE {
                return Err(MapItemPickupError::GoldLimit);
            }
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Currency,
                ..MapItemPickupOutcome::default()
            }
        }
        10 => {
            player.gems = player
                .gems
                .saturating_add(i64::from(item.quantity))
                .min(nro_domain::MAX_GAME_VALUE);
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Currency,
                ..MapItemPickupOutcome::default()
            }
        }
        34 => {
            player.ruby = player
                .ruby
                .saturating_add(i64::from(item.quantity))
                .min(nro_domain::MAX_GAME_VALUE);
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Currency,
                ..MapItemPickupOutcome::default()
            }
        }
        _ if item.template_id.0 == 74 => {
            player.hp = player.max_hp;
            player.mp = player.max_mp;
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Vitals,
                ..MapItemPickupOutcome::default()
            }
        }
        _ if item.template_id.0 == 453 => {
            player.has_tennis_spaceship = true;
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Bag,
                ..MapItemPickupOutcome::default()
            }
        }
        _ if item.template_id.0 == 568 => {
            player.mabu_egg.get_or_insert(nro_domain::MabuEggState {
                created_at_ms: now_ms,
                incubation_ms: 86_400_000,
            });
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Bag,
                ..MapItemPickupOutcome::default()
            }
        }
        _ if matches!(item.template_id.0, 517 | 1627) => {
            player.inventory_capacity = player
                .inventory_capacity
                .checked_add(1)
                .ok_or(MapItemPickupError::InvalidState)?;
            player.inventory_slot_created_at_ms.push(now_ms);
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Bag,
                ..MapItemPickupOutcome::default()
            }
        }
        _ if item.template_id.0 == 518 => {
            player.box_capacity = player
                .box_capacity
                .checked_add(1)
                .ok_or(MapItemPickupError::InvalidState)?;
            player.box_slot_created_at_ms.push(now_ms);
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Bag,
                ..MapItemPickupOutcome::default()
            }
        }
        _ => deliver_inventory_map_item(catalog, player, item, now_ms)?,
    };
    Ok(outcome)
}

fn deliver_inventory_map_item(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    item: &MapItem,
    now_ms: u64,
) -> Result<MapItemPickupOutcome, MapItemPickupError> {
    if item.template_id.0 == 648
        && !player
            .inventory
            .iter()
            .any(|stored| stored.template_id.0 == 649)
    {
        return Err(MapItemPickupError::RequiredItemMissing(649));
    }
    add_item(
        catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        nro_domain::ItemStack {
            slot: 0,
            template_id: item.template_id,
            quantity: i64::from(item.quantity),
            options: item.options.clone(),
            created_at_ms: now_ms,
        },
    )
    .map_err(|error| match error {
        crate::ItemTransferError::InventoryFull => MapItemPickupError::InventoryFull,
        _ => MapItemPickupError::InvalidState,
    })?;
    if item.template_id.0 == 648 {
        consume_inventory_item(player, 649, now_ms)?;
    }
    let task_update = advance_pick_item_task(catalog, player, item.template_id, now_ms)
        .map_err(|_| MapItemPickupError::InvalidState)?;
    Ok(MapItemPickupOutcome {
        player_update: MapItemPlayerUpdate::Bag,
        task_update,
    })
}

fn consume_inventory_item(
    player: &mut PlayerSnapshot,
    template_id: i16,
    now_ms: u64,
) -> Result<(), MapItemPickupError> {
    let item_index = player
        .inventory
        .iter()
        .enumerate()
        .filter(|(_, item)| item.template_id.0 == template_id)
        .min_by_key(|(_, item)| item.slot)
        .map(|(index, _)| index)
        .ok_or(MapItemPickupError::RequiredItemMissing(template_id))?;
    if player.inventory[item_index].quantity > 1 {
        player.inventory[item_index].quantity -= 1;
        return Ok(());
    }
    let slot = usize::from(player.inventory[item_index].slot);
    if slot >= player.inventory_capacity
        || player.inventory_slot_created_at_ms.len() != player.inventory_capacity
    {
        return Err(MapItemPickupError::InvalidState);
    }
    player.inventory.remove(item_index);
    player.inventory_slot_created_at_ms[slot] = now_ms;
    compact_slots(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
    )
    .map_err(|_| MapItemPickupError::InvalidState)
}

pub fn encode_map_item_pickup(item: &MapItem) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_i16(java_i16(item.id));
    writer.write_utf(&pickup_notice(item))?;
    writer.write_i16(if item.quantity > i32::from(i16::MAX) {
        9_999
    } else {
        java_i16(item.quantity)
    });
    Ok(writer.into_message(-20))
}

fn is_special_map_item(item: &MapItem) -> bool {
    item.item_type == 13
        || (353..=360).contains(&item.template_id.0)
        || (372..=378).contains(&item.template_id.0)
        || item.template_id.0 == 362
}

fn pickup_notice(item: &MapItem) -> String {
    if matches!(item.item_type, 9 | 10 | 34) {
        return if item.quantity > i32::from(i16::MAX) {
            format!(
                "Bạn vừa nhận được {} {}",
                format_java_quantity(i64::from(item.quantity)),
                item.template_name
            )
        } else {
            String::new()
        };
    }
    match item.template_id.0 {
        73 | 14..=20 | 702..=708 | 925..=931 => String::new(),
        74 => format!("Bạn mới vừa ăn {}", item.template_name),
        78 => "Wow, một cậu bé dễ thương!".to_owned(),
        _ => format!("Bạn nhận được {}", item.template_name),
    }
}

fn format_java_quantity(value: i64) -> String {
    let digits = value.to_string();
    let mut formatted = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push('.');
        }
        formatted.push(character);
    }
    formatted
}

fn java_i16(value: i32) -> i16 {
    let bytes = value.to_be_bytes();
    i16::from_be_bytes([bytes[2], bytes[3]])
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::{ItemTemplate, TaskMainTemplate, TaskSubTemplate};
    use nro_domain::{AccountId, Gender, ItemTemplateId, PlayerId, Position};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        for (id, name, item_type) in [
            (18, "Ngọc Rồng 5 sao", 12),
            (74, "Đùi gà nướng", 12),
            (78, "Em bé", 12),
            (453, "Chiến thuyền Tennis", 27),
            (568, "Quả Trứng", 27),
            (517, "Mở rộng hành trang", 27),
            (518, "Mở rộng rương đồ", 27),
            (648, "Hộp quà giáng sinh", 27),
            (649, "Tất,vớ giáng sinh", 27),
            (1627, "TT", 27),
        ] {
            catalog.items.insert(
                ItemTemplateId(id),
                ItemTemplate {
                    id: ItemTemplateId(id),
                    name: name.to_owned(),
                    item_type,
                    gender: 3,
                    description: String::new(),
                    level: 0,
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
        catalog.tasks.insert(
            3,
            TaskMainTemplate {
                id: 3,
                name: "Strange object".to_owned(),
                detail: String::new(),
                power_potential_reward: 0,
                sub_tasks: (0..3)
                    .map(|index| TaskSubTemplate {
                        name: format!("Step {index}"),
                        max_count: 1,
                        notify: String::new(),
                        npc_id: -1,
                        map_id: -1,
                    })
                    .collect(),
            },
        );
        catalog
    }

    fn player() -> Box<PlayerSnapshot> {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "picker".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        Box::new(repository.load_by_account(AccountId(1)).unwrap().unwrap())
    }

    fn map_item() -> MapItem {
        MapItem {
            id: 7,
            template_id: ItemTemplateId(18),
            template_name: "Ngọc Rồng 5 sao".to_owned(),
            item_type: 12,
            quantity: 1,
            position: Position { x: 100, y: 200 },
            owner: Some(PlayerId(1)),
            clan_id: None,
            options: Vec::new(),
            created_at_ms: 0,
        }
    }

    #[test]
    fn pickup_adds_java_default_option_and_packet_minus_twenty() {
        let catalog = catalog();
        let mut player = player();
        let outcome = deliver_map_item(&catalog, &mut player, &map_item(), 123).unwrap();

        assert_eq!(
            outcome,
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Bag,
                task_update: TaskProgressUpdate::NoChange,
            }
        );
        let picked = player
            .inventory
            .iter()
            .find(|item| item.template_id == ItemTemplateId(18))
            .unwrap();
        assert_eq!(picked.options[0].option_id, 73);
        let message = encode_map_item_pickup(&map_item()).unwrap();
        assert_eq!(message.command, -20);
        assert_eq!(&message.payload[..2], &[0, 7]);
        assert!(message.payload.ends_with(&[0, 1]));
        let mut reader = message.reader();
        assert_eq!(reader.read_i16().unwrap(), 7);
        assert_eq!(reader.read_utf().unwrap(), "");
    }

    #[test]
    fn full_bag_does_not_mutate_player() {
        let catalog = catalog();
        let mut player = player();
        player.inventory_capacity = 0;
        player.inventory.clear();
        player.inventory_slot_created_at_ms.clear();
        let before = player.clone();

        assert_eq!(
            deliver_map_item(&catalog, &mut player, &map_item(), 123),
            Err(MapItemPickupError::InventoryFull)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn failed_task_item_delivery_does_not_advance_or_timestamp_the_task() {
        let catalog = catalog();
        let mut player = player();
        player.inventory_capacity = 0;
        player.inventory.clear();
        player.inventory_slot_created_at_ms.clear();
        player.main_task.id = 3;
        player.main_task.index = 1;
        player.main_task.last_updated_at_ms = 7;
        let before = player.clone();
        let mut baby = map_item();
        baby.template_id = ItemTemplateId(78);

        let baby_template = catalog.items.get(&baby.template_id).unwrap();
        baby.template_name = baby_template.name.clone();
        baby.item_type = baby_template.item_type;

        assert_eq!(
            deliver_map_item(&catalog, &mut player, &baby, 123),
            Err(MapItemPickupError::InventoryFull)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn christmas_gift_requires_and_atomically_consumes_stocking_649() {
        let catalog = catalog();
        let mut gift = map_item();
        gift.template_id = ItemTemplateId(648);
        gift.template_name = "Hộp quà giáng sinh".to_owned();
        gift.item_type = 27;

        let mut player = player();
        let before = player.clone();
        assert_eq!(
            deliver_map_item(&catalog, &mut player, &gift, 123),
            Err(MapItemPickupError::RequiredItemMissing(649))
        );
        assert_eq!(player, before);

        player.inventory.push(nro_domain::ItemStack {
            slot: 5,
            template_id: ItemTemplateId(649),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 100,
        });
        player.inventory_slot_created_at_ms[5] = 100;
        let outcome = deliver_map_item(&catalog, &mut player, &gift, 123).unwrap();

        assert_eq!(outcome.player_update, MapItemPlayerUpdate::Bag);
        assert!(
            player
                .inventory
                .iter()
                .any(|item| item.template_id == ItemTemplateId(648))
        );
        assert!(
            player
                .inventory
                .iter()
                .all(|item| item.template_id != ItemTemplateId(649))
        );
    }

    #[test]
    fn capacity_pickups_expand_java_bag_and_box_without_storing_the_token() {
        let catalog = catalog();
        let mut player = player();
        let bag_capacity = player.inventory_capacity;
        let box_capacity = player.box_capacity;

        for (template_id, template_name) in [(517, "Mở rộng hành trang"), (1627, "TT")] {
            let mut item = map_item();
            item.template_id = ItemTemplateId(template_id);
            item.template_name = template_name.to_owned();
            item.item_type = 27;
            assert_eq!(
                deliver_map_item(&catalog, &mut player, &item, 123)
                    .unwrap()
                    .player_update,
                MapItemPlayerUpdate::Bag
            );
        }
        let mut box_expansion = map_item();
        box_expansion.template_id = ItemTemplateId(518);
        box_expansion.template_name = "Mở rộng rương đồ".to_owned();
        box_expansion.item_type = 27;
        assert_eq!(
            deliver_map_item(&catalog, &mut player, &box_expansion, 456)
                .unwrap()
                .player_update,
            MapItemPlayerUpdate::Bag
        );

        assert_eq!(player.inventory_capacity, bag_capacity + 2);
        assert_eq!(player.box_capacity, box_capacity + 1);
        assert_eq!(player.inventory_slot_created_at_ms.len(), bag_capacity + 2);
        assert_eq!(player.box_slot_created_at_ms.len(), box_capacity + 1);
        assert!(
            player
                .inventory
                .iter()
                .all(|item| { !matches!(item.template_id.0, 517 | 518 | 1627) })
        );
    }

    #[test]
    fn roasted_chicken_74_restores_vitals_without_entering_the_bag() {
        let catalog = catalog();
        let mut player = player();
        player.hp = 1;
        player.mp = 2;
        let inventory_before = player.inventory.clone();
        let mut chicken = map_item();
        chicken.template_id = ItemTemplateId(74);
        chicken.template_name = "Đùi gà nướng".to_owned();

        let outcome = deliver_map_item(&catalog, &mut player, &chicken, 123).unwrap();

        assert_eq!(
            outcome,
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Vitals,
                ..MapItemPickupOutcome::default()
            }
        );
        assert_eq!((player.hp, player.mp), (player.max_hp, player.max_mp));
        assert_eq!(player.inventory, inventory_before);
        assert_eq!(pickup_notice(&chicken), "Bạn mới vừa ăn Đùi gà nướng");
    }

    #[test]
    fn baby_78_advances_java_task_3_1_after_atomic_bag_delivery() {
        let catalog = catalog();
        let mut player = player();
        player.main_task.id = 3;
        player.main_task.index = 1;
        let mut baby = map_item();
        baby.template_id = ItemTemplateId(78);
        baby.template_name = "Em bé".to_owned();

        let outcome = deliver_map_item(&catalog, &mut player, &baby, 456).unwrap();

        assert_eq!(
            outcome,
            MapItemPickupOutcome {
                player_update: MapItemPlayerUpdate::Bag,
                task_update: TaskProgressUpdate::NextSubTask,
            }
        );
        assert_eq!(player.main_task.java_code(), Some(6_148));
        assert_eq!(player.main_task.last_updated_at_ms, 456);
        assert!(
            player
                .inventory
                .iter()
                .any(|item| item.template_id == ItemTemplateId(78))
        );
    }

    #[test]
    fn tennis_spaceship_453_sets_the_persisted_flag_without_storing_an_item() {
        let catalog = catalog();
        let mut player = player();
        let inventory_before = player.inventory.clone();
        let mut spaceship = map_item();
        spaceship.template_id = ItemTemplateId(453);
        spaceship.template_name = "Chiến thuyền Tennis".to_owned();
        spaceship.item_type = 27;

        let outcome = deliver_map_item(&catalog, &mut player, &spaceship, 456).unwrap();

        assert_eq!(outcome.player_update, MapItemPlayerUpdate::Bag);
        assert!(player.has_tennis_spaceship);
        assert_eq!(player.inventory, inventory_before);
    }

    #[test]
    fn mabu_egg_568_creates_the_java_one_day_aggregate_without_a_bag_item() {
        let catalog = catalog();
        let mut player = player();
        let inventory_before = player.inventory.clone();
        let mut egg = map_item();
        egg.template_id = ItemTemplateId(568);
        egg.template_name = "Quả Trứng".to_owned();
        egg.item_type = 27;

        let outcome = deliver_map_item(&catalog, &mut player, &egg, 456).unwrap();

        assert_eq!(outcome.player_update, MapItemPlayerUpdate::Bag);
        assert_eq!(
            player.mabu_egg,
            Some(nro_domain::MabuEggState {
                created_at_ms: 456,
                incubation_ms: 86_400_000,
            })
        );
        assert_eq!(player.inventory, inventory_before);

        deliver_map_item(&catalog, &mut player, &egg, 999).unwrap();
        assert_eq!(player.mabu_egg.unwrap().created_at_ms, 456);
    }
}
