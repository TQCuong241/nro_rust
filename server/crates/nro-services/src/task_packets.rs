use crate::ServiceError;
use nro_data::{GameCatalog, TaskSubTemplate};
use nro_domain::{Gender, ItemTemplateId, MapId, MobTemplateId, NpcTemplateId, PlayerSnapshot};
use nro_protocol::{Message, MessageWriter};

const BARDOCK_TASK_ID: i16 = 31;
const BARDOCK_MAP: MapId = MapId(160);
const PLANT_MAPS: std::ops::RangeInclusive<i16> = 160..=163;
const PLANT_FOREST: MapId = MapId(161);
const BARDOCK_NPC: i16 = 70;
const BERRY_NPC: i16 = 71;
const FOOD_BASKET: ItemTemplateId = ItemTemplateId(993);
const FOOD_BASKETS_REQUIRED: i64 = 99;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TaskProgressUpdate {
    #[default]
    NoChange,
    CountUpdated,
    NextSubTask,
    NextMainTask,
}

pub fn encode_main_task(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    let task = catalog
        .tasks
        .get(&player.main_task.id)
        .ok_or(ServiceError::InvalidState("main task template is missing"))?;
    let current_index = usize::from(player.main_task.index);
    if current_index >= task.sub_tasks.len() {
        return Err(ServiceError::InvalidState(
            "main task sub-task index is invalid",
        ));
    }
    let sub_task_count = u8::try_from(task.sub_tasks.len())
        .map_err(|_| ServiceError::InvalidState("main task has more than 255 sub tasks"))?;
    let mut writer = MessageWriter::new();
    writer.write_i16(task.id);
    writer.write_u8(player.main_task.index);
    writer.write_utf(&format!("{}[{}]", task.name, task.id))?;
    let mut detail = transform_task_text(&task.detail, player.gender);
    if matches!(task.id, 24 | 25 | 27 | 28) {
        detail = detail.replace("Cùng 2 đồng bang diệt", "Tiêu diệt");
    } else if task.id == 13 {
        detail = detail.replace(
            "Cùng phối hợp với 1 người đồng đội lên đường làm nhiệm vụ",
            "Lên đường làm nhiệm vụ (có thể tự đánh 1 mình)",
        );
    } else if task.id == 15 {
        detail = detail
            .replace("Cùng ít nhất 2 thành viên trong\r\nbang tiêu diệt", "Tiêu diệt")
            .replace("Cùng ít nhất 2 thành viên trong\nbang tiêu diệt", "Tiêu diệt");
    }
    writer.write_utf(&detail)?;
    writer.write_u8(sub_task_count);
    for sub_task in &task.sub_tasks {
        write_sub_task(&mut writer, sub_task, player.gender)?;
    }
    writer.write_i16(player.main_task.count);
    for sub_task in &task.sub_tasks {
        writer.write_i16(sub_task.max_count);
    }
    Ok(writer.into_message(40))
}

#[must_use]
pub fn encode_next_sub_task() -> Message {
    Message::new(41, Vec::new())
}

#[must_use]
pub fn encode_task_count_update(count: i16, x: i16, y: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(count);
    writer.write_i16(x);
    writer.write_i16(y);
    writer.into_message(43)
}

pub fn advance_kill_mob_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    mob_template_id: MobTemplateId,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    if !mob_has_direct_task(mob_template_id)
        || (matches!(mob_template_id.0, 80 | 81)
            && (!PLANT_MAPS.contains(&player.map_id.0)
                || (player.main_task.index == 8 && player.map_id != PLANT_FOREST)))
    {
        return Ok(TaskProgressUpdate::NoChange);
    }

    let mut progress = player.main_task;
    progress.last_updated_at_ms = now_ms;
    if !mob_matches_current_task(mob_template_id, progress.id, progress.index) {
        player.main_task = progress;
        return Ok(TaskProgressUpdate::NoChange);
    }

    let update = advance_current_task(catalog, player, &mut progress)?;
    player.main_task = progress;
    Ok(update)
}

pub fn advance_pick_item_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    item_template_id: ItemTemplateId,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    if item_template_id == FOOD_BASKET
        && (player.main_task.id, player.main_task.index) == (BARDOCK_TASK_ID, 7)
    {
        let count = task_item_count(player, FOOD_BASKET).min(FOOD_BASKETS_REQUIRED) as i16;
        if player.main_task.count != count {
            player.main_task.count = count;
            player.main_task.last_updated_at_ms = now_ms;
            return Ok(TaskProgressUpdate::CountUpdated);
        }
        return Ok(TaskProgressUpdate::NoChange);
    }
    let Some((task_id, task_index)) = pick_item_task(item_template_id) else {
        return Ok(TaskProgressUpdate::NoChange);
    };

    let mut progress = player.main_task;
    // Java updates this timestamp before checking whether the mapped task is current.
    progress.last_updated_at_ms = now_ms;
    if (progress.id, progress.index) != (task_id, task_index) {
        player.main_task = progress;
        return Ok(TaskProgressUpdate::NoChange);
    }

    let update = advance_current_task(catalog, player, &mut progress)?;
    player.main_task = progress;
    Ok(update)
}

pub fn advance_go_to_map_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    let target = go_to_map_task(player.map_id, player.position.x);
    advance_sequential_tasks(catalog, player, target, now_ms)
}

pub fn advance_get_item_box_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    let mut progress = player.main_task;
    progress.last_updated_at_ms = now_ms;
    if (progress.id, progress.index) != (0, 3) {
        player.main_task = progress;
        return Ok(TaskProgressUpdate::NoChange);
    }

    let update = advance_current_task(catalog, player, &mut progress)?;
    player.main_task = progress;
    Ok(update)
}

pub fn advance_talk_npc_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    npc_template_id: NpcTemplateId,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    let targets = talk_npc_tasks(player, npc_template_id);
    if targets.is_empty() {
        return Ok(TaskProgressUpdate::NoChange);
    }

    let mut progress = player.main_task;
    for (task_id, task_index) in targets {
        // Java's OR chains call doneTask in order and stop at the first match.
        progress.last_updated_at_ms = now_ms;
        if (progress.id, progress.index) == (*task_id, *task_index) {
            let delivery = task_delivery(progress, npc_template_id);
            if let Some((template_id, required, message)) = delivery {
                if task_item_count(player, template_id) < required {
                    return Err(ServiceError::InvalidState(message));
                }
                if template_id == FOOD_BASKET {
                    progress.count = (FOOD_BASKETS_REQUIRED - 1) as i16;
                }
            }
            let update = advance_current_task(catalog, player, &mut progress)?;
            if let Some((template_id, mut remaining, _)) = delivery {
                for item in &mut player.inventory {
                    if item.template_id == template_id && remaining > 0 {
                        let consumed = item.quantity.max(0).min(remaining);
                        item.quantity -= consumed;
                        remaining -= consumed;
                        if item.quantity == 0
                            && let Some(timestamp) = player
                                .inventory_slot_created_at_ms
                                .get_mut(usize::from(item.slot))
                        {
                            *timestamp = 0;
                        }
                    }
                }
                player.inventory.retain(|item| item.quantity > 0);
            }
            player.main_task = progress;
            return Ok(update);
        }
    }
    player.main_task = progress;
    Ok(TaskProgressUpdate::NoChange)
}

pub fn task_delivery(
    task: nro_domain::MainTaskProgress,
    npc: NpcTemplateId,
) -> Option<(ItemTemplateId, i64, &'static str)> {
    match (task.id, task.index, npc.0) {
        (2, 1, 0..=2) => Some((ItemTemplateId(73), 10, "Con cần mang đủ 10 đùi gà trong hành trang để giao cho ông.")),
        (3, 2, 0..=2) => Some((ItemTemplateId(78), 1, "Con cần mang em bé trong hành trang về giao cho ông.")),
        (BARDOCK_TASK_ID, 7, BARDOCK_NPC) => Some((FOOD_BASKET, FOOD_BASKETS_REQUIRED, "Hãy mang đủ 99 giỏ thức ăn trong hành trang đến cho Bardock.")),
        _ => None,
    }
}

fn task_item_count(player: &PlayerSnapshot, template: ItemTemplateId) -> i64 {
    player.inventory.iter()
        .filter(|item| item.template_id == template)
        .fold(0_i64, |total, item| total.saturating_add(item.quantity.max(0)))
}

pub fn talk_npc_task_dialogue(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    completed: nro_domain::MainTaskProgress,
) -> String {
    let text = match (completed.id, completed.index) {
        (0, 2) => "Con mới đi đâu về thế? Con hãy đến rương đồ để lấy rađa, sau đó thu hoạch những hạt đậu trên cây đậu thần kia! Đi đến gần và chạm nhanh 2 lần vào rương để mở, rồi chọn lấy rađa.".to_owned(),
        (0, 5) => "Tốt lắm! Rađa giúp con biết HP và KI, đậu thần giúp con hồi phục khi yếu đi. Bây giờ con hãy ra %1 đánh ngã 5 mộc nhân, rồi về gặp ông nhé!".to_owned(),
        (1, 1) => "Con hãy đến %3, đánh bọn %4 và mang về cho ông 10 cái đùi gà. Nhớ dùng đậu thần khi hết HP hoặc KI nhé!".to_owned(),
        (2, 1) => "Tốt lắm, đủ 10 đùi gà rồi! Ông sẽ nướng ở đống lửa gần kia. Vừa có một vật thể rơi tại %5, con hãy đến kiểm tra. Con cũng có thể dùng tiềm năng để nâng HP, KI và sức đánh.".to_owned(),
        (3, 2) => "Con đã đưa em bé về an toàn rồi! Ông sẽ đặt tên em là Goku. Có bầy mãnh thú xuất hiện tại Trạm tàu vũ trụ, con hãy đến đó xem sao nhé!".to_owned(),
        (9, 0) => "Tên sát thủ Tàu Pảy Pảy vừa xuất hiện tại Rừng Karin để cướp Ngọc Rồng! Khi đụng độ hắn hãy mau chóng bay lên Tháp Karin nhờ Thần Mèo giúp đỡ!".to_owned(),
        (9, 3) => "Tàu Pảy Pảy là tên sát thủ rất nguy hiểm! Con hãy nói chuyện với ta và chọn 'Tập luyện' để đánh thắng ta trước, rồi xuống Rừng Karin tiêu diệt hắn!".to_owned(),
        (10, 2) => "Tuyệt vời! Con đã tiêu diệt được Tàu Pảy Pảy và bảo vệ Ngọc Rồng! Hãy về báo cáo tin vui với %2 ngay đi!".to_owned(),
        _ => catalog.tasks.get(&player.main_task.id)
            .and_then(|task| task.sub_tasks.get(usize::from(player.main_task.index)))
            .map_or_else(|| "Con làm tốt lắm! Hãy tiếp tục nhiệm vụ nhé.".to_owned(), |task| format!("Con làm tốt lắm! Tiếp theo: {}.", task.name)),
    };
    transform_task_text(&text, player.gender)
}

pub fn advance_kill_player_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    let mut progress = player.main_task;
    progress.last_updated_at_ms = now_ms;
    if (progress.id, progress.index) != (16, 0) {
        player.main_task = progress;
        return Ok(TaskProgressUpdate::NoChange);
    }

    let update = advance_current_task(catalog, player, &mut progress)?;
    player.main_task = progress;
    Ok(update)
}

pub fn advance_power_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    const POWER_TASKS: &[(i64, (i16, u8))] = &[
        (16_000, (7, 0)),
        (40_000, (8, 0)),
        (200_000, (14, 0)),
        (500_000, (15, 0)),
        (1_500_000, (17, 0)),
        (5_000_000, (18, 0)),
        (50_000_000, (20, 0)),
        (15_000_000, (19, 0)),
    ];
    let current = (player.main_task.id, player.main_task.index);
    let reached = POWER_TASKS
        .iter()
        .any(|(required, target)| *target == current && player.power >= *required);
    advance_sequential_tasks(catalog, player, reached.then_some(current), now_ms)
}

pub fn advance_use_potential_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    advance_sequential_tasks(catalog, player, [(3, 0)], now_ms)
}

pub fn advance_use_item_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    item_template_id: ItemTemplateId,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    let targets = (item_template_id.0 == 992).then_some((BARDOCK_TASK_ID, 1));
    advance_sequential_tasks(catalog, player, targets, now_ms)
}

pub fn advance_magic_tree_confirm_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    npc_template_id: NpcTemplateId,
    menu_context: i32,
    selection: i8,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    let targets = (npc_template_id.0 == 4 && matches!(menu_context, 501 | 502) && selection == 0)
        .then_some((0, 4));
    advance_sequential_tasks(catalog, player, targets, now_ms)
}

pub fn advance_join_clan_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    advance_sequential_tasks(catalog, player, [(12, 0)], now_ms)
}

pub fn advance_arena_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    advance_sequential_tasks(catalog, player, [(18, 1)], now_ms)
}

pub fn advance_encounter_tau_pay_pay_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    advance_sequential_tasks(catalog, player, [(9, 1)], now_ms)
}

pub fn advance_kill_boss_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    boss_id: i32,
    current_level: i8,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    let targets = boss_task_targets(boss_id, current_level);
    advance_sequential_tasks(catalog, player, targets.iter().copied(), now_ms)
}

fn advance_sequential_tasks(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    targets: impl IntoIterator<Item = (i16, u8)>,
    now_ms: u64,
) -> Result<TaskProgressUpdate, ServiceError> {
    let mut progress = player.main_task;
    let mut update = TaskProgressUpdate::NoChange;
    for (task_id, task_index) in targets {
        progress.last_updated_at_ms = now_ms;
        if (progress.id, progress.index) == (task_id, task_index) {
            update = advance_current_task(catalog, player, &mut progress)?;
            break;
        }
    }
    player.main_task = progress;
    Ok(update)
}

fn boss_task_targets(boss_id: i32, current_level: i8) -> &'static [(i16, u8)] {
    match boss_id {
        -20 => &[(21, 0)],
        -21 => &[(21, 1)],
        -22 => &[(21, 2)],
        -23 => &[(22, 0)],
        -24 => &[(22, 1)],
        -26 => &[(22, 2)],
        -27 => &[(22, 3)],
        -28 => match current_level {
            0 => &[(23, 0)],
            1 => &[(23, 1)],
            2 => &[(23, 2)],
            _ => &[],
        },
        -30 => &[(25, 1)],
        -31 => &[(25, 2)],
        -34 => &[(26, 1)],
        -33 => &[(26, 2)],
        -32 => &[(26, 3)],
        -36 => &[(27, 2)],
        -35 => &[(27, 1)],
        -37 => &[(27, 3)],
        -100 => match current_level {
            0 => &[(28, 1)],
            1 => &[(28, 2)],
            2 => &[(28, 3)],
            _ => &[],
        },
        -108..=-102 => &[(29, 3)],
        -101 if current_level == 1 => &[(29, 4)],
        -233 => &[(30, 1)],
        -234 => &[(30, 2)],
        -238 => &[(30, 3)],
        -237 => &[(30, 5)],
        -235 => &[(30, 4)],
        -236 => &[(30, 6)],
        -4 => &[(19, 1)],
        -10024 => &[(10, 0)],
        -117 | -89 => &[(9, 1), (10, 1)],
        _ => &[],
    }
}

fn advance_current_task(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    progress: &mut nro_domain::MainTaskProgress,
) -> Result<TaskProgressUpdate, ServiceError> {
    let task = catalog
        .tasks
        .get(&progress.id)
        .ok_or(ServiceError::InvalidState("main task template is missing"))?;
    let current_index = usize::from(progress.index);
    let current = task
        .sub_tasks
        .get(current_index)
        .ok_or(ServiceError::InvalidState(
            "main task sub-task index is invalid",
        ))?;
    progress.count = progress
        .count
        .checked_add(1)
        .ok_or(ServiceError::InvalidState("main task count overflowed"))?;
    if progress.count < current.max_count {
        return Ok(TaskProgressUpdate::CountUpdated);
    }

    progress.count = 0;
    if current_index + 1 < task.sub_tasks.len() {
        progress.index = progress
            .index
            .checked_add(1)
            .ok_or(ServiceError::InvalidState("main task index overflowed"))?;
        return Ok(TaskProgressUpdate::NextSubTask);
    }

    let next_id = match progress.id {
        3 => 4 + i16::from(gender_code(player.gender)),
        4..=6 => 7,
        id => id
            .checked_add(1)
            .ok_or(ServiceError::InvalidState("main task id overflowed"))?,
    };
    let next_task = catalog
        .tasks
        .get(&next_id)
        .ok_or(ServiceError::InvalidState(
            "next main task template is missing",
        ))?;
    if next_task.sub_tasks.is_empty() {
        return Err(ServiceError::InvalidState(
            "next main task has no sub tasks",
        ));
    }
    let reward = task.power_potential_reward.max(0);
    if reward > 0 {
        let cap = usize::try_from(player.limit_power).ok()
            .and_then(|index| catalog.power_limits.get(index))
            .or_else(|| catalog.power_limits.last())
            .map_or(nro_domain::MAX_GAME_VALUE, |limit| limit.power);
        let gain = reward.min(cap.saturating_sub(player.power).max(0))
            .min(nro_domain::MAX_GAME_VALUE.saturating_sub(player.potential).max(0));
        player.power += gain;
        player.potential += gain;
    }
    progress.id = next_id;
    progress.index = 0;
    Ok(TaskProgressUpdate::NextMainTask)
}

fn mob_has_direct_task(mob_template_id: MobTemplateId) -> bool {
    matches!(
        mob_template_id.0,
        0 | 4
            | 5
            | 6
            | 7
            | 8
            | 9
            | 16
            | 17
            | 18
            | 22
            | 23
            | 24
            | 25
            | 26
            | 27
            | 39
            | 40
            | 41
            | 42
            | 43
            | 58
            | 60
            | 62
            | 65
            | 80
            | 81
    )
}

fn mob_matches_current_task(mob_template_id: MobTemplateId, task_id: i16, index: u8) -> bool {
    matches!(
        (mob_template_id.0, task_id, index),
        (0, 1, 0)
            | (4, 4, 0)
            | (4, 5 | 6, 1)
            | (5, 4, 1)
            | (5, 5, 0)
            | (5, 6, 2)
            | (6, 4 | 5, 2)
            | (6, 6, 0)
            | (7..=9, 7, 1)
            | (16, 13, 0)
            | (17, 13, 1)
            | (18, 13, 2)
            | (22, 15, 1)
            | (23, 15, 2)
            | (24, 15, 3)
            | (25, 17, 2)
            | (26, 17, 3)
            | (27, 17, 1)
            | (39, 20, 1)
            | (40, 20, 2)
            | (41, 20, 3)
            | (42, 20, 4)
            | (43, 20, 5)
            | (58, 24, 4)
            | (60, 25, 3)
            | (62, 27, 4)
            | (65, 28, 4)
            | (80 | 81, BARDOCK_TASK_ID, 3 | 8)
    )
}

fn pick_item_task(item_template_id: ItemTemplateId) -> Option<(i16, u8)> {
    match item_template_id.0 {
        73 => Some((2, 0)),
        78 => Some((3, 1)),
        20 => Some((8, 1)),
        85 => Some((14, 1)),
        380 => Some((29, 1)),
        992 => Some((BARDOCK_TASK_ID, 0)),
        _ => None,
    }
}

fn go_to_map_task(map_id: MapId, x: i16) -> Option<(i16, u8)> {
    match map_id.0 {
        39..=41 if x >= 362 => Some((0, 0)),
        21..=23 => Some((0, 1)),
        47 => Some((8, 3)),
        93 => Some((25, 0)),
        104 => Some((26, 0)),
        97 => Some((27, 0)),
        100 => Some((28, 0)),
        103 => Some((29, 2)),
        114 => Some((30, 0)),
        46 => Some((9, 2)),
        _ => None,
    }
}

fn talk_npc_tasks(player: &PlayerSnapshot, npc_template_id: NpcTemplateId) -> &'static [(i16, u8)] {
    const EARTH_MASTER: &[(i16, u8)] = &[
        (11, 0),
        (12, 1),
        (13, 3),
        (14, 2),
        (15, 4),
        (16, 1),
        (17, 4),
        (18, 2),
        (20, 6),
        (21, 3),
        (22, 4),
        (23, 3),
        (24, 2),
        (19, 2),
    ];
    const PLANET_MASTER: &[(i16, u8)] = &[
        (11, 0),
        (12, 1),
        (13, 3),
        (14, 2),
        (15, 4),
        (16, 1),
        (17, 4),
        (18, 2),
        (20, 6),
        (21, 3),
        (22, 4),
        (23, 3),
        (19, 2),
    ];
    const HOME_ELDER: &[(i16, u8)] = &[
        (0, 2),
        (0, 5),
        (1, 1),
        (2, 1),
        (3, 2),
        (4, 3),
        (5, 3),
        (6, 3),
        (7, 3),
        (8, 2),
        (10, 3),
        (11, 1),
        (24, 0),
    ];
    const BO_MONG: &[(i16, u8)] = &[(9, 0), (10, 2)];
    const TRANSPORT: &[(i16, u8)] = &[(19, 3), (20, 6), (21, 4)];
    const VILLAGE_SHOP: &[(i16, u8)] = &[(7, 2)];
    const FUTURE_BULMA: &[(i16, u8)] = &[
        (24, 3),
        (24, 5),
        (25, 4),
        (26, 4),
        (27, 5),
        (28, 5),
        (29, 5),
    ];
    const CALICK: &[(i16, u8)] = &[(24, 1)];
    const KARIN_POWER: &[(i16, u8)] = &[(29, 0)];
    const KARIN_TOWER: &[(i16, u8)] = &[(9, 3)];
    const OSIN: &[(i16, u8)] = &[(30, 7)];
    const NONE: &[(i16, u8)] = &[];

    match npc_template_id.0 {
        13 if player.gender == Gender::Earth => EARTH_MASTER,
        13 if player.map_id == MapId(5) => &[(24, 2)],
        14 if player.gender == Gender::Namek => PLANET_MASTER,
        15 if player.gender == Gender::Saiyan => PLANET_MASTER,
        id @ 0..=2 if id == i16::from(transform_task_npc(-2, player.gender)) => HOME_ELDER,
        17 => BO_MONG,
        10..=12 if player.map_id == MapId(19) => TRANSPORT,
        id @ 7..=9 if id == 7 + i16::from(gender_code(player.gender)) => VILLAGE_SHOP,
        37 => FUTURE_BULMA,
        38 if player.map_id == MapId(27) => CALICK,
        18 if player.main_task.id == 29 && player.map_id == MapId(46) && player.base_damage >= 10_000 => KARIN_POWER,
        BARDOCK_NPC if player.map_id == BARDOCK_MAP => &[(BARDOCK_TASK_ID, 2), (BARDOCK_TASK_ID, 4), (BARDOCK_TASK_ID, 6), (BARDOCK_TASK_ID, 7), (BARDOCK_TASK_ID, 9)],
        BERRY_NPC if player.map_id == BARDOCK_MAP => &[(BARDOCK_TASK_ID, 5)],
        18 => KARIN_TOWER,
        44 => OSIN,
        _ => NONE,
    }
}

fn write_sub_task(
    writer: &mut MessageWriter,
    sub_task: &TaskSubTemplate,
    gender: Gender,
) -> Result<(), ServiceError> {
    writer.write_utf(&transform_task_text(&sub_task.name, gender))?;
    writer.write_i8(transform_task_npc(sub_task.npc_id, gender));
    writer.write_i16(transform_task_map(sub_task.map_id, gender));
    writer.write_utf(&transform_task_text(&sub_task.notify, gender))?;
    Ok(())
}

pub(crate) fn transform_task_map(map_id: i16, gender: Gender) -> i16 {
    let by_gender = |earth, namek, saiyan| match gender {
        Gender::Earth => earth,
        Gender::Namek => namek,
        Gender::Saiyan => saiyan,
    };
    match map_id {
        -2 => 21 + i16::from(gender_code(gender)),
        -3 => by_gender(1, 8, 15),
        -4 => by_gender(39, 40, 41),
        // Java contains a duplicate MAP_200 branch, so MAP_500 (-5) remains unchanged.
        -6 => by_gender(24, 25, 26),
        -7 => by_gender(3, 11, 17),
        -8 => by_gender(0, 7, 14),
        -9 => by_gender(5, 13, 20),
        -10 => by_gender(4, 12, 18),
        -11 => by_gender(29, 13, 20),
        _ => map_id,
    }
}

fn transform_task_npc(npc_id: i8, gender: Gender) -> i8 {
    let by_gender = |earth, namek, saiyan| match gender {
        Gender::Earth => earth,
        Gender::Namek => namek,
        Gender::Saiyan => saiyan,
    };
    match npc_id {
        -2 => by_gender(0, 2, 1),
        -3 => by_gender(10, 11, 12),
        -4 => by_gender(7, 8, 9),
        -5 => by_gender(13, 14, 15),
        _ => npc_id,
    }
}

fn transform_task_text(text: &str, gender: Gender) -> String {
    let values = match gender {
        Gender::Earth => [
            ("%14", "thằn lằn mẹ"),
            ("%13", "Rừng nấm"),
            ("%10", "Quy Lão Kame"),
            ("%11", "Đảo Kamê"),
            ("%12", "ốc mượn hồn"),
            ("%1", "Làng Aru"),
            ("%2", "ông Gôhan"),
            ("%4", "khủng long"),
            ("%3", "Đồi hoa cúc"),
            ("%5", "Vách núi Aru"),
            ("%6", "Thung lũng tre"),
            ("%7", "Dr. Brief"),
            ("%9", "thằn lằn bay"),
            ("%8", "Bunma"),
        ],
        Gender::Namek => [
            ("%14", "phi long mẹ"),
            ("%13", "Thung lũng Namếc"),
            ("%10", "Trưởng lão Guru"),
            ("%11", "Đảo Guru"),
            ("%12", "ốc sên"),
            ("%1", "Làng Mori"),
            ("%2", "ông Moori"),
            ("%4", "lợn lòi"),
            ("%3", "Đồi nấm tím"),
            ("%5", "Vách núi Moori"),
            ("%6", "Thị trấn Moori"),
            ("%7", "Cargo"),
            ("%9", "phi long"),
            ("%8", "Dende"),
        ],
        Gender::Saiyan => [
            ("%14", "quỷ bay mẹ"),
            ("%13", "Rừng nguyên sinh"),
            ("%10", "Vua Vegeta"),
            ("%11", "Vách núi đen"),
            ("%12", "heo Xayda mẹ"),
            ("%1", "Làng Kakarot"),
            ("%2", "ông Paragus"),
            ("%4", "quỷ đất"),
            ("%3", "Đồi hoang"),
            ("%5", "Vách núi Kakarot"),
            ("%6", "Làng Plant"),
            ("%7", "Cui"),
            ("%9", "quỷ bay"),
            ("%8", "Appule"),
        ],
    };
    values
        .into_iter()
        .fold(text.to_owned(), |text, (pattern, replacement)| {
            text.replace(pattern, replacement)
        })
}

fn gender_code(gender: Gender) -> i8 {
    match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::{TaskMainTemplate, TaskSubTemplate};
    use nro_domain::{AccountId, ItemTemplateId, MainTaskProgress};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn player(gender: Gender) -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(2),
                name: "tasker".to_owned(),
                gender,
                head: 0,
            })
            .unwrap();
        let mut player = repository.load_by_account(AccountId(2)).unwrap().unwrap();
        player.main_task = MainTaskProgress {
            id: 2,
            index: 1,
            count: 7,
            last_updated_at_ms: 0,
        };
        player
    }

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        catalog.tasks.insert(
            2,
            TaskMainTemplate {
                id: 2,
                name: "Nhiệm vụ tìm thức ăn".to_owned(),
                detail: "Tìm đến %3, tiêu diệt %4".to_owned(),
                power_potential_reward: 0,
                sub_tasks: vec![
                    TaskSubTemplate {
                        name: "Thu thập 10 đùi gà".to_owned(),
                        max_count: 10,
                        notify: String::new(),
                        npc_id: -1,
                        map_id: -3,
                    },
                    TaskSubTemplate {
                        name: "Báo cáo với %2".to_owned(),
                        max_count: 1,
                        notify: "Quay về với %2".to_owned(),
                        npc_id: -2,
                        map_id: -2,
                    },
                ],
            },
        );
        catalog
    }

    fn insert_task(catalog: &mut GameCatalog, id: i16, max_counts: &[i16]) {
        catalog.tasks.insert(
            id,
            TaskMainTemplate {
                id,
                name: format!("Task {id}"),
                detail: String::new(),
                power_potential_reward: 0,
                sub_tasks: max_counts
                    .iter()
                    .enumerate()
                    .map(|(index, max_count)| TaskSubTemplate {
                        name: format!("Step {index}"),
                        max_count: *max_count,
                        notify: String::new(),
                        npc_id: -1,
                        map_id: -1,
                    })
                    .collect(),
            },
        );
    }

    #[test]
    fn main_task_packet_matches_java_command_40_and_gender_transforms() {
        let message = encode_main_task(&catalog(), &player(Gender::Earth)).unwrap();
        assert_eq!(message.command, 40);
        let mut reader = message.reader();
        assert_eq!(reader.read_i16().unwrap(), 2);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_utf().unwrap(), "Nhiệm vụ tìm thức ăn[2]");
        assert_eq!(
            reader.read_utf().unwrap(),
            "Tìm đến Đồi hoa cúc, tiêu diệt khủng long"
        );
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_utf().unwrap(), "Thu thập 10 đùi gà");
        assert_eq!(reader.read_i8().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), 1);
        assert_eq!(reader.read_utf().unwrap(), "");
        assert_eq!(reader.read_utf().unwrap(), "Báo cáo với ông Gôhan");
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.read_i16().unwrap(), 21);
        assert_eq!(reader.read_utf().unwrap(), "Quay về với ông Gôhan");
        assert_eq!(reader.read_i16().unwrap(), 7);
        assert_eq!(reader.read_i16().unwrap(), 10);
        assert_eq!(reader.read_i16().unwrap(), 1);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn task_transforms_preserve_the_java_map_500_bug_and_placeholder_order() {
        assert_eq!(transform_task_map(-5, Gender::Saiyan), -5);
        assert_eq!(
            transform_task_text("%1/%10/%14", Gender::Namek),
            "Làng Mori/Trưởng lão Guru/phi long mẹ"
        );
        assert_eq!(encode_next_sub_task(), Message::new(41, Vec::new()));
    }

    #[test]
    fn kill_mob_progress_matches_java_count_and_sub_task_transition() {
        let mut catalog = GameCatalog::default();
        catalog.tasks.insert(
            1,
            TaskMainTemplate {
                id: 1,
                name: "Nhiệm vụ tập luyện".to_owned(),
                detail: String::new(),
                power_potential_reward: 0,
                sub_tasks: vec![
                    TaskSubTemplate {
                        name: "Đánh ngã 2 mộc nhân".to_owned(),
                        max_count: 2,
                        notify: String::new(),
                        npc_id: -1,
                        map_id: -1,
                    },
                    TaskSubTemplate {
                        name: "Báo cáo".to_owned(),
                        max_count: 1,
                        notify: String::new(),
                        npc_id: -2,
                        map_id: -2,
                    },
                ],
            },
        );
        let mut player = player(Gender::Earth);
        player.main_task = MainTaskProgress {
            id: 1,
            index: 0,
            count: 0,
            last_updated_at_ms: 0,
        };

        assert_eq!(
            advance_kill_mob_task(&catalog, &mut player, MobTemplateId(0), 100).unwrap(),
            TaskProgressUpdate::CountUpdated
        );
        assert_eq!(player.main_task.count, 1);
        assert_eq!(player.main_task.last_updated_at_ms, 100);
        assert_eq!(
            advance_kill_mob_task(&catalog, &mut player, MobTemplateId(0), 200).unwrap(),
            TaskProgressUpdate::NextSubTask
        );
        assert_eq!((player.main_task.index, player.main_task.count), (1, 0));
    }

    #[test]
    fn clan_mob_tasks_can_be_completed_solo() {
        let cases = [
            (16, 13, 0),
            (17, 13, 1),
            (18, 13, 2),
            (22, 15, 1),
            (23, 15, 2),
            (24, 15, 3),
        ];
        for (mob_id, task_id, task_index) in cases {
            let mut catalog = GameCatalog::default();
            let mut max_counts = vec![1; usize::from(task_index) + 2];
            max_counts[usize::from(task_index)] = 30;
            insert_task(&mut catalog, task_id, &max_counts);
            let mut player = player(Gender::Earth);
            player.clan_id = None;
            player.main_task = MainTaskProgress {
                id: task_id,
                index: task_index,
                count: 28,
                last_updated_at_ms: 7,
            };

            assert_eq!(
                advance_kill_mob_task(&catalog, &mut player, MobTemplateId(mob_id), 100).unwrap(),
                TaskProgressUpdate::CountUpdated
            );
            assert_eq!(player.main_task.count, 29);
            assert_eq!(player.main_task.last_updated_at_ms, 100);
            assert_eq!(
                advance_kill_mob_task(&catalog, &mut player, MobTemplateId(mob_id), 200).unwrap(),
                TaskProgressUpdate::NextSubTask
            );
            assert_eq!(player.main_task.index, task_index + 1);
            assert_eq!(player.main_task.count, 0);
        }
    }

    #[test]
    fn xen_mob_tasks_can_be_completed_solo() {
        let cases = [(58, 24, 4), (60, 25, 3), (62, 27, 4), (65, 28, 4)];
        for (mob_id, task_id, task_index) in cases {
            let mut catalog = GameCatalog::default();
            let mut max_counts = vec![1; usize::from(task_index) + 1];
            max_counts[usize::from(task_index)] = 2;
            insert_task(&mut catalog, task_id, &max_counts);
            let mut player = player(Gender::Earth);
            player.clan_id = None;
            player.main_task = MainTaskProgress {
                id: task_id,
                index: task_index,
                count: 0,
                last_updated_at_ms: 7,
            };

            assert_eq!(
                advance_kill_mob_task(&catalog, &mut player, MobTemplateId(mob_id), 100).unwrap(),
                TaskProgressUpdate::CountUpdated
            );
            assert_eq!(player.main_task.count, 1);
            assert_eq!(player.main_task.last_updated_at_ms, 100);
        }
    }

    #[test]
    fn pick_item_progress_maps_all_five_java_task_items() {
        let cases = [
            (73, 2, 0),
            (78, 3, 1),
            (20, 8, 1),
            (85, 14, 1),
            (380, 29, 1),
        ];
        let mut catalog = GameCatalog::default();
        insert_task(&mut catalog, 2, &[2, 1]);
        insert_task(&mut catalog, 3, &[1, 2, 1]);
        insert_task(&mut catalog, 8, &[1, 2, 1]);
        insert_task(&mut catalog, 14, &[1, 2, 1]);
        insert_task(&mut catalog, 29, &[1, 2, 1]);

        for (item_template_id, task_id, task_index) in cases {
            let mut player = player(Gender::Earth);
            player.main_task = MainTaskProgress {
                id: task_id,
                index: task_index,
                count: 0,
                last_updated_at_ms: 7,
            };

            assert_eq!(
                advance_pick_item_task(
                    &catalog,
                    &mut player,
                    ItemTemplateId(item_template_id),
                    123,
                )
                .unwrap(),
                TaskProgressUpdate::CountUpdated
            );
            assert_eq!(player.main_task.count, 1);
            assert_eq!(player.main_task.last_updated_at_ms, 123);
        }
    }

    #[test]
    fn pick_item_progress_matches_java_timestamp_rules_when_task_does_not_match() {
        let catalog = GameCatalog::default();
        let mut player = player(Gender::Earth);
        player.main_task = MainTaskProgress {
            id: 2,
            index: 1,
            count: 0,
            last_updated_at_ms: 7,
        };

        assert_eq!(
            advance_pick_item_task(&catalog, &mut player, ItemTemplateId(73), 123).unwrap(),
            TaskProgressUpdate::NoChange
        );
        assert_eq!(player.main_task.last_updated_at_ms, 123);

        assert_eq!(
            advance_pick_item_task(&catalog, &mut player, ItemTemplateId(18), 456).unwrap(),
            TaskProgressUpdate::NoChange
        );
        assert_eq!(player.main_task.last_updated_at_ms, 123);
    }

    #[test]
    fn go_to_map_progress_keeps_xen_and_mabu_destinations_separate() {
        let cases = [
            (39, 362, 0, 0),
            (40, 362, 0, 0),
            (41, 362, 0, 0),
            (21, 0, 0, 1),
            (22, 0, 0, 1),
            (23, 0, 0, 1),
            (47, 0, 8, 3),
            (93, 0, 25, 0),
            (104, 0, 26, 0),
            (97, 0, 27, 0),
            (100, 0, 28, 0),
            (103, 0, 29, 2),
            (114, 0, 30, 0),
            (46, 0, 9, 2),
        ];
        let mut catalog = GameCatalog::default();
        insert_task(&mut catalog, 0, &[2, 2]);
        insert_task(&mut catalog, 8, &[1, 1, 1, 2]);
        insert_task(&mut catalog, 9, &[1, 1, 2]);
        insert_task(&mut catalog, 25, &[2]);
        insert_task(&mut catalog, 26, &[2]);
        insert_task(&mut catalog, 27, &[2]);
        insert_task(&mut catalog, 28, &[2]);
        insert_task(&mut catalog, 29, &[1, 1, 2]);
        insert_task(&mut catalog, 30, &[2]);

        for (map_id, x, task_id, task_index) in cases {
            let mut player = player(Gender::Earth);
            player.map_id = MapId(map_id);
            player.position.x = x;
            player.main_task = MainTaskProgress {
                id: task_id,
                index: task_index,
                count: 0,
                last_updated_at_ms: 7,
            };

            assert_eq!(
                advance_go_to_map_task(&catalog, &mut player, 123).unwrap(),
                TaskProgressUpdate::CountUpdated
            );
            assert_eq!(player.main_task.count, 1);
            assert_eq!(player.main_task.last_updated_at_ms, 123);
        }
    }

    #[test]
    fn go_to_map_progress_preserves_java_position_and_timestamp_conditions() {
        let catalog = GameCatalog::default();
        let mut player = player(Gender::Earth);
        player.map_id = MapId(39);
        player.position.x = 361;
        player.main_task = MainTaskProgress {
            id: 0,
            index: 0,
            count: 0,
            last_updated_at_ms: 7,
        };

        assert_eq!(
            advance_go_to_map_task(&catalog, &mut player, 123).unwrap(),
            TaskProgressUpdate::NoChange
        );
        assert_eq!(player.main_task.last_updated_at_ms, 7);

        player.map_id = MapId(21);
        player.main_task.id = 2;
        assert_eq!(
            advance_go_to_map_task(&catalog, &mut player, 456).unwrap(),
            TaskProgressUpdate::NoChange
        );
        assert_eq!(player.main_task.last_updated_at_ms, 456);
    }

    #[test]
    fn get_item_box_progress_matches_java_task_0_3_and_timestamp_rule() {
        let mut catalog = GameCatalog::default();
        insert_task(&mut catalog, 0, &[1, 1, 1, 1, 1]);
        let mut player = player(Gender::Earth);
        player.main_task = MainTaskProgress {
            id: 0,
            index: 3,
            count: 0,
            last_updated_at_ms: 7,
        };

        assert_eq!(
            advance_get_item_box_task(&catalog, &mut player, 123).unwrap(),
            TaskProgressUpdate::NextSubTask
        );
        assert_eq!((player.main_task.index, player.main_task.count), (4, 0));
        assert_eq!(player.main_task.last_updated_at_ms, 123);

        player.main_task.id = 2;
        player.main_task.index = 0;
        assert_eq!(
            advance_get_item_box_task(&catalog, &mut player, 456).unwrap(),
            TaskProgressUpdate::NoChange
        );
        assert_eq!(player.main_task.last_updated_at_ms, 456);
    }

    #[test]
    fn talk_npc_task_targets_preserve_java_groups_and_conditions() {
        let mut player = player(Gender::Earth);
        assert_eq!(
            talk_npc_tasks(&player, NpcTemplateId(13)),
            &[
                (11, 0),
                (12, 1),
                (13, 3),
                (14, 2),
                (15, 4),
                (16, 1),
                (17, 4),
                (18, 2),
                (20, 6),
                (21, 3),
                (22, 4),
                (23, 3),
                (24, 2),
                (19, 2),
            ]
        );
        assert!(talk_npc_tasks(&player, NpcTemplateId(14)).is_empty());
        player.gender = Gender::Namek;
        assert_eq!(
            talk_npc_tasks(&player, NpcTemplateId(14)),
            &[
                (11, 0),
                (12, 1),
                (13, 3),
                (14, 2),
                (15, 4),
                (16, 1),
                (17, 4),
                (18, 2),
                (20, 6),
                (21, 3),
                (22, 4),
                (23, 3),
                (19, 2),
            ]
        );
        assert!(talk_npc_tasks(&player, NpcTemplateId(0)).is_empty());
        assert_eq!(
            talk_npc_tasks(&player, NpcTemplateId(2)),
            &[
                (0, 2),
                (0, 5),
                (1, 1),
                (2, 1),
                (3, 2),
                (4, 3),
                (5, 3),
                (6, 3),
                (7, 3),
                (8, 2),
                (10, 3),
                (11, 1),
                (24, 0),
            ]
        );
        player.map_id = MapId(19);
        assert_eq!(
            talk_npc_tasks(&player, NpcTemplateId(10)),
            &[(19, 3), (20, 6), (21, 4)]
        );
        player.map_id = MapId(24);
        assert!(talk_npc_tasks(&player, NpcTemplateId(10)).is_empty());
        assert_eq!(
            talk_npc_tasks(&player, NpcTemplateId(37)),
            &[
                (24, 3),
                (24, 5),
                (25, 4),
                (26, 4),
                (27, 5),
                (28, 5),
                (29, 5),
            ]
        );
    }

    #[test]
    fn talk_npc_progress_advances_home_elder_and_karin_tasks_atomically() {
        let mut catalog = GameCatalog::default();
        insert_task(&mut catalog, 0, &[1, 1, 1, 1]);
        insert_task(&mut catalog, 9, &[1, 1, 1, 2]);
        insert_task(&mut catalog, 29, &[2]);
        let mut player = player(Gender::Earth);
        player.main_task = MainTaskProgress {
            id: 0,
            index: 2,
            count: 0,
            last_updated_at_ms: 7,
        };

        assert_eq!(
            advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(0), 123).unwrap(),
            TaskProgressUpdate::NextSubTask
        );
        assert_eq!((player.main_task.id, player.main_task.index), (0, 3));

        player.main_task = MainTaskProgress {
            id: 29,
            index: 0,
            count: 0,
            last_updated_at_ms: 7,
        };
        player.base_damage = 10_000;
        player.map_id = MapId(46);
        assert_eq!(
            advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(18), 456).unwrap(),
            TaskProgressUpdate::CountUpdated
        );
        assert_eq!(player.main_task.count, 1);

        player.main_task = MainTaskProgress {
            id: 9,
            index: 3,
            count: 0,
            last_updated_at_ms: 7,
        };
        player.base_damage = 9_999;
        assert_eq!(
            advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(18), 789).unwrap(),
            TaskProgressUpdate::CountUpdated
        );
        assert_eq!(player.main_task.count, 1);
    }

    #[test]
    fn kill_player_progress_matches_java_task_16_0() {
        let mut catalog = GameCatalog::default();
        insert_task(&mut catalog, 16, &[2, 1]);
        let mut player = player(Gender::Earth);
        player.main_task = MainTaskProgress {
            id: 16,
            index: 0,
            count: 0,
            last_updated_at_ms: 7,
        };

        assert_eq!(
            advance_kill_player_task(&catalog, &mut player, 123).unwrap(),
            TaskProgressUpdate::CountUpdated
        );
        assert_eq!(player.main_task.count, 1);
        assert_eq!(player.main_task.last_updated_at_ms, 123);

        player.main_task.id = 15;
        assert_eq!(
            advance_kill_player_task(&catalog, &mut player, 456).unwrap(),
            TaskProgressUpdate::NoChange
        );
        assert_eq!(player.main_task.last_updated_at_ms, 456);
    }

    #[test]
    fn power_progress_preserves_java_threshold_and_call_order() {
        let mut catalog = GameCatalog::default();
        insert_task(&mut catalog, 19, &[2]);
        insert_task(&mut catalog, 20, &[2]);
        let mut player = player(Gender::Earth);
        player.power = 50_000_000;
        player.main_task = MainTaskProgress {
            id: 19,
            index: 0,
            count: 0,
            last_updated_at_ms: 7,
        };

        assert_eq!(
            advance_power_task(&catalog, &mut player, 123).unwrap(),
            TaskProgressUpdate::CountUpdated
        );
        assert_eq!(player.main_task.count, 1);
        assert_eq!(player.main_task.last_updated_at_ms, 123);

        player.main_task = MainTaskProgress {
            id: 20,
            index: 0,
            count: 0,
            last_updated_at_ms: 7,
        };
        assert_eq!(
            advance_power_task(&catalog, &mut player, 456).unwrap(),
            TaskProgressUpdate::CountUpdated
        );
        assert_eq!(player.main_task.count, 1);
        assert_eq!(player.main_task.last_updated_at_ms, 456);
    }

    #[test]
    fn bardock_quest_requires_ring_trip_kills_delivery_and_reports_once() {
        let mut catalog = GameCatalog::default();
        insert_task(&mut catalog, 31, &[1, 1, 1, 5_000, 1, 1, 1, 99, 1_000, 1]);
        catalog.tasks.get_mut(&31).unwrap().power_potential_reward = 10_000_000;
        insert_task(&mut catalog, 32, &[-1]);
        let mut player = player(Gender::Earth);
        player.main_task = MainTaskProgress { id: 31, ..MainTaskProgress::default() };
        let ring = ItemTemplateId(992);
        assert_eq!(advance_pick_item_task(&catalog, &mut player, ring, 1).unwrap(), TaskProgressUpdate::NextSubTask);
        assert_eq!(advance_use_item_task(&catalog, &mut player, ring, 2).unwrap(), TaskProgressUpdate::NextSubTask);
        player.map_id = MapId(47);
        assert_eq!(advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(70), 3).unwrap(), TaskProgressUpdate::NoChange);
        player.map_id = MapId(160);
        assert_eq!(advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(70), 4).unwrap(), TaskProgressUpdate::NextSubTask);
        player.main_task.count = 4_999;
        assert_eq!(advance_kill_mob_task(&catalog, &mut player, MobTemplateId(81), 5).unwrap(), TaskProgressUpdate::NextSubTask);
        for npc in [70, 71, 70] {
            assert_eq!(advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(npc), 6).unwrap(), TaskProgressUpdate::NextSubTask);
        }
        player.inventory.clear();
        player.inventory.push(nro_domain::ItemStack {
            slot: 0, template_id: FOOD_BASKET, quantity: 98, options: vec![], created_at_ms: 7,
        });
        assert_eq!(advance_pick_item_task(&catalog, &mut player, FOOD_BASKET, 7).unwrap(), TaskProgressUpdate::CountUpdated);
        assert_eq!(player.main_task.count, 98);
        assert!(advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(70), 8).is_err());
        assert_eq!(player.inventory[0].quantity, 98);
        player.inventory[0].quantity = 100;
        assert_eq!(advance_pick_item_task(&catalog, &mut player, FOOD_BASKET, 9).unwrap(), TaskProgressUpdate::CountUpdated);
        assert_eq!(player.main_task.count, 99);
        assert_eq!(advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(70), 10).unwrap(), TaskProgressUpdate::NextSubTask);
        assert_eq!(player.inventory[0].quantity, 1);
        assert_eq!(advance_kill_mob_task(&catalog, &mut player, MobTemplateId(80), 11).unwrap(), TaskProgressUpdate::NoChange);
        player.map_id = MapId(161);
        player.main_task.count = 999;
        assert_eq!(advance_kill_mob_task(&catalog, &mut player, MobTemplateId(80), 12).unwrap(), TaskProgressUpdate::NextSubTask);
        player.map_id = MapId(160);
        let (power, potential) = (player.power, player.potential);
        assert_eq!(advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(70), 13).unwrap(), TaskProgressUpdate::NextMainTask);
        assert_eq!(advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(70), 14).unwrap(), TaskProgressUpdate::NoChange);
        assert_eq!(player.main_task.id, 32);
        assert_eq!((player.power, player.potential), (power + 10_000_000, potential + 10_000_000));
    }

    #[test]
    fn potential_item_magic_tree_and_clan_triggers_match_java_tasks() {
        let mut catalog = GameCatalog::default();
        insert_task(&mut catalog, 0, &[2, 2, 2, 2, 2]);
        insert_task(&mut catalog, 3, &[2]);
        insert_task(&mut catalog, 12, &[2]);
        insert_task(&mut catalog, 31, &[2, 2]);
        let mut player = player(Gender::Earth);

        player.main_task = MainTaskProgress {
            id: 3,
            index: 0,
            count: 0,
            last_updated_at_ms: 7,
        };
        assert_eq!(
            advance_use_potential_task(&catalog, &mut player, 100).unwrap(),
            TaskProgressUpdate::CountUpdated
        );

        player.main_task = MainTaskProgress {
            id: 31,
            index: 1,
            count: 0,
            last_updated_at_ms: 7,
        };
        assert_eq!(
            advance_use_item_task(&catalog, &mut player, ItemTemplateId(992), 200).unwrap(),
            TaskProgressUpdate::CountUpdated
        );
        assert_eq!(
            advance_use_item_task(&catalog, &mut player, ItemTemplateId(991), 300).unwrap(),
            TaskProgressUpdate::NoChange
        );
        assert_eq!(player.main_task.last_updated_at_ms, 200);

        player.main_task = MainTaskProgress {
            id: 0,
            index: 4,
            count: 0,
            last_updated_at_ms: 7,
        };
        assert_eq!(
            advance_magic_tree_confirm_task(&catalog, &mut player, NpcTemplateId(4), 501, 0, 400,)
                .unwrap(),
            TaskProgressUpdate::CountUpdated
        );

        player.main_task = MainTaskProgress {
            id: 12,
            index: 0,
            count: 0,
            last_updated_at_ms: 7,
        };
        assert_eq!(
            advance_join_clan_task(&catalog, &mut player, 500).unwrap(),
            TaskProgressUpdate::CountUpdated
        );
    }

    #[test]
    fn boss_progress_keeps_levels_and_mabu_floors_separate() {
        let mut catalog = GameCatalog::default();
        insert_task(&mut catalog, 23, &[2, 2, 2]);
        insert_task(&mut catalog, 29, &[2, 2, 2, 2, 2]);
        insert_task(&mut catalog, 30, &[2, 2, 2, 2, 2, 2, 2]);
        let mut player = player(Gender::Earth);

        player.main_task = MainTaskProgress {
            id: 23,
            index: 2,
            count: 0,
            last_updated_at_ms: 7,
        };
        assert_eq!(
            advance_kill_boss_task(&catalog, &mut player, -28, 2, 100).unwrap(),
            TaskProgressUpdate::CountUpdated
        );

        player.main_task = MainTaskProgress {
            id: 29,
            index: 3,
            count: 0,
            last_updated_at_ms: 7,
        };
        assert_eq!(
            advance_kill_boss_task(&catalog, &mut player, -108, 0, 200).unwrap(),
            TaskProgressUpdate::CountUpdated
        );

        player.main_task = MainTaskProgress {
            id: 30,
            index: 5,
            count: 0,
            last_updated_at_ms: 7,
        };
        assert_eq!(
            advance_kill_boss_task(&catalog, &mut player, -237, 0, 300).unwrap(),
            TaskProgressUpdate::CountUpdated
        );
        assert_eq!(player.main_task.last_updated_at_ms, 300);
        assert_eq!(advance_kill_boss_task(&catalog, &mut player, -233, 0, 350).unwrap(), TaskProgressUpdate::NoChange);
        player.main_task.index = 2;
        player.main_task.count = 1;
        assert_eq!(advance_kill_boss_task(&catalog, &mut player, -234, 0, 360).unwrap(), TaskProgressUpdate::NextSubTask);
        assert_eq!((player.main_task.index, player.main_task.count), (3, 0));

        player.main_task.last_updated_at_ms = 9;
        assert_eq!(
            advance_kill_boss_task(&catalog, &mut player, -28, 9, 400).unwrap(),
            TaskProgressUpdate::NoChange
        );
        assert_eq!(player.main_task.last_updated_at_ms, 9);
    }

    #[test]
    fn task_count_packet_matches_java_command_43_payload() {
        assert_eq!(
            encode_task_count_update(4, 0, 0),
            Message::new(43, vec![0, 4, 0, 0, 0, 0])
        );
    }

    #[test]
    fn tau_pay_pay_tasks_9_and_10_complete_end_to_end() {
        let mut catalog = GameCatalog::default();
        insert_task(&mut catalog, 9, &[-1, -1, -1, -1]);
        insert_task(&mut catalog, 10, &[-1, -1, -1, -1]);
        insert_task(&mut catalog, 11, &[-1, -1]);

        let mut player = player(Gender::Earth);
        player.main_task = MainTaskProgress {
            id: 9,
            index: 0,
            count: 0,
            last_updated_at_ms: 1,
        };

        // 9.0 -> 9.1: Talk to Bo Mong (NPC 17)
        assert_eq!(
            advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(17), 10).unwrap(),
            TaskProgressUpdate::NextSubTask
        );
        assert_eq!((player.main_task.id, player.main_task.index), (9, 1));

        // 9.1 -> 9.2: Encounter Tau Pay Pay (-117)
        assert_eq!(
            advance_encounter_tau_pay_pay_task(&catalog, &mut player, 20).unwrap(),
            TaskProgressUpdate::NextSubTask
        );
        assert_eq!((player.main_task.id, player.main_task.index), (9, 2));

        // 9.2 -> 9.3: Flee up to Karin Tower (Map 46)
        player.map_id = MapId(46);
        assert_eq!(
            advance_go_to_map_task(&catalog, &mut player, 30).unwrap(),
            TaskProgressUpdate::NextSubTask
        );
        assert_eq!((player.main_task.id, player.main_task.index), (9, 3));

        // 9.3 -> 10.0: Talk to Than Meo Karin (NPC 18)
        assert_eq!(
            advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(18), 40).unwrap(),
            TaskProgressUpdate::NextMainTask
        );
        assert_eq!((player.main_task.id, player.main_task.index), (10, 0));

        // 10.0 -> 10.1: Defeat Than Meo Karin (-10024)
        assert_eq!(
            advance_kill_boss_task(&catalog, &mut player, -10024, 0, 50).unwrap(),
            TaskProgressUpdate::NextSubTask
        );
        assert_eq!((player.main_task.id, player.main_task.index), (10, 1));

        // 10.1 -> 10.2: Defeat Tau Pay Pay (-117)
        assert_eq!(
            advance_kill_boss_task(&catalog, &mut player, -117, 0, 60).unwrap(),
            TaskProgressUpdate::NextSubTask
        );
        assert_eq!((player.main_task.id, player.main_task.index), (10, 2));

        // 10.2 -> 10.3: Report to Bo Mong (NPC 17)
        assert_eq!(
            advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(17), 70).unwrap(),
            TaskProgressUpdate::NextSubTask
        );
        assert_eq!((player.main_task.id, player.main_task.index), (10, 3));

        // 10.3 -> 11.0: Report to Home Elder (NPC 0)
        assert_eq!(
            advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(0), 80).unwrap(),
            TaskProgressUpdate::NextMainTask
        );
        assert_eq!((player.main_task.id, player.main_task.index), (11, 0));

        // Also verify 1-shotting Tau Pay Pay (-117) directly during 9.1 advances to 9.2 (not skipping to 10.2)
        player.main_task = MainTaskProgress {
            id: 9,
            index: 1,
            count: 0,
            last_updated_at_ms: 90,
        };
        assert_eq!(
            advance_kill_boss_task(&catalog, &mut player, -117, 0, 100).unwrap(),
            TaskProgressUpdate::NextSubTask
        );
        assert_eq!((player.main_task.id, player.main_task.index), (9, 2));
    }
}
