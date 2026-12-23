use super::{OpenNpcMenu, OpenNpcMenuContext, RuntimeHandler, SessionState, black_ball_clock, unix_time_millis};
use nro_data::GameCatalog;
use nro_domain::{DAILY_TASK_LIMIT, DailyTaskAssignment, MapId, NpcTemplateId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{encode_currency, encode_npc_menu};

const DIFFICULTIES: [&str; 5] = ["Dễ", "Bình thường", "Khó", "Siêu khó", "Địa ngục"];
const REWARD_GOLD: i64 = 100_000;
const GOLD_TASK_ID: i32 = 58;

impl RuntimeHandler {
    pub(super) fn handle_open_side_task(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
    ) -> Vec<Message> {
        let daily = player.item_time.daily_task.for_day(day_at(unix_time_millis()));
        let remaining = DAILY_TASK_LIMIT - daily.claimed;
        let (title, options, context) = if let Some(task) = daily.assignment {
            let name = task_name(&self.catalog(), task);
            let difficulty = DIFFICULTIES[usize::from(task.difficulty)];
            let percent = task.count * 100 / task.target;
            (
                format!("{name} ({difficulty})\nTiến độ {}/{}, đạt {percent}%\nCòn {remaining}/{DAILY_TASK_LIMIT} nhiệm vụ hôm nay", task.count, task.target),
                vec!["Trả nhiệm\nvụ", "Hủy nhiệm\nvụ", "Từ chối"],
                OpenNpcMenuContext::SideTaskMenu,
            )
        } else {
            if remaining == 0 {
                return Self::notice("Hôm nay bạn đã hoàn thành hết nhiệm vụ hàng ngày rồi!");
            }
            (
                format!("Hãy chọn độ khó. Còn {remaining}/{DAILY_TASK_LIMIT} nhiệm vụ hôm nay."),
                DIFFICULTIES.into_iter().chain(["Từ chối"]).collect(),
                OpenNpcMenuContext::SideTaskDifficulty,
            )
        };
        let message = match encode_npc_menu(npc, &title, options) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "side_task_menu", &error),
        };
        self.open_npc_menus.lock().expect("open menus lock poisoned").insert(
            session.id, OpenNpcMenu { map: player.map_id, npc, context },
        );
        vec![message]
    }

    pub(super) fn handle_side_task_menu_selection(
        &self,
        session: SessionContext,
        selection: usize,
    ) -> Vec<Message> {
        if selection > 1 {
            return Vec::new();
        }
        let mut capsule=false;
        let updated = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let daily = player.item_time.daily_task.for_day(day_at(unix_time_millis()));
            let Some(task) = daily.assignment else {
                return Self::notice("Bạn chưa nhận nhiệm vụ hàng ngày hôm nay.");
            };
            if selection == 1 {
                player.item_time.daily_task.assignment = None;
                return Self::notice("Đã hủy nhiệm vụ hàng ngày.");
            }
            if task.count < task.target || daily.claimed >= DAILY_TASK_LIMIT {
                return Self::notice("Bạn chưa thể trả nhiệm vụ này.");
            }
            let Some(gold) = player.gold.checked_add(REWARD_GOLD).filter(|gold| *gold <= nro_domain::MAX_GAME_VALUE) else {
                return Self::notice("Vàng đã đầy. Hãy giảm số vàng đang mang rồi quay lại trả nhiệm vụ.");
            };
            let now=unix_time_millis();
            if task.difficulty==3 && self.noel.active(now){
                let mut next=player.as_ref().clone();
                capsule=match super::noel::hard_task(&self.catalog(), &mut next,now){
                    Ok(reward)=>reward,Err(e)=>return Self::notice(&e),
                };
                player.replace_dirty(next);
            }
            player.gold = gold;
            player.item_time.daily_task.claimed += 1;
            player.item_time.daily_task.assignment = None;
            player.as_ref().clone()
        };
        let mut messages = vec![encode_currency(&updated, self.client_version(session.id))];
        if capsule{
            messages.extend(nro_services::encode_item_bag_update(&self.catalog(),&updated));
            messages.extend(Self::notice("Đủ 3 nhiệm vụ siêu khó. Bạn nhận 1 Capsule Ngọc Rồng Băng!"));
        }
        messages.extend(Self::notice("Hoàn thành nhiệm vụ! Bạn nhận được 100.000 vàng."));
        messages
    }

    pub(super) fn handle_side_task_difficulty_selection(
        &self,
        session: SessionContext,
        selection: usize,
    ) -> Vec<Message> {
        if selection >= DIFFICULTIES.len() {
            return Vec::new();
        }
        let catalog = self.catalog();
        let day = day_at(unix_time_millis());
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            return Vec::new();
        };
        let mut daily = player.item_time.daily_task.for_day(day);
        if daily.assignment.is_some() || daily.claimed >= DAILY_TASK_LIMIT {
            return Self::notice("Hãy mở lại mục nhiệm vụ hàng ngày để xem tiến độ.");
        }
        let Some((assignment, map)) = choose_task(&catalog, player, selection, self.next_drop_entropy()) else {
            return Self::notice("Không tìm thấy nhiệm vụ phù hợp.");
        };
        daily.assignment = Some(assignment);
        player.item_time.daily_task = daily;
        let name = task_name(&catalog, assignment);
        let where_to = map.and_then(|id| catalog.maps.get(&id)).map_or_else(
            String::new, |map| format!(" Có thể thực hiện tại {}.", map.name),
        );
        Self::notice(&format!("Đã nhận nhiệm vụ: {name}.{where_to}"))
    }
}

pub(super) fn day_at(now_ms: u64) -> u64 {
    black_ball_clock(now_ms).day
}

fn task_name(catalog: &GameCatalog, task: DailyTaskAssignment) -> String {
    if let Some(template) = catalog.side_tasks.get(&task.template_id) {
        return template.name.replace("%1", &task.target.to_string());
    }
    if let Some(mob) = task.mob_id.and_then(|id| catalog.mobs.get(&id)) {
        return format!("Tiêu diệt {} {}", task.target, mob.name);
    }
    format!("Nhặt {} vàng", task.target)
}

fn choose_task(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    difficulty: usize,
    seed: u64,
) -> Option<(DailyTaskAssignment, Option<MapId>)> {
    let attack = player.derived_stats().attack.max(1);
    let planet = match player.gender {
        nro_domain::Gender::Earth => 0,
        nro_domain::Gender::Namek => 1,
        nro_domain::Gender::Saiyan => 2,
    };
    let mut candidates = Vec::new();
    for template in catalog.side_tasks.values() {
        let Some((min, max)) = template.max_count_by_level[difficulty].split_once('-')
            .and_then(|(a, b)| Some((a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?)))
            .filter(|(min, max)| *min > 0 && min <= max && *max <= i64::from(i32::MAX))
        else {
            continue;
        };
        let target = min + (seed % ((max - min + 1) as u64)) as i64;
        let mut assignment = DailyTaskAssignment {
            template_id: template.id, difficulty: difficulty as u8, mob_id: None, count: 0, target,
        };
        if template.id == GOLD_TASK_ID {
            candidates.push((assignment, None));
        } else if let Some(name) = template.name.split_once("%1 ").map(|(_, name)| normalized(name)) {
            // Legacy IDs are ordered by the quest list, not by monster ID.
            let best = catalog.maps.values()
                .filter(|map| match map.id.0 {
                    0..=20 | 27..=38 => player.main_task.id >= 4 || map.planet == planet,
                    63..=83 => player.main_task.id >= 19,
                    92..=100 => player.main_task.id >= 24,
                    105..=110 => (105..=110).contains(&player.map_id.0),
                    _ => false,
                })
                .flat_map(|map| map.mob_spawns.iter().map(move |spawn| (map, spawn)))
                .filter(|(_, spawn)| {
                    spawn.max_hp <= attack.saturating_mul(20)
                        && catalog.mobs.get(&spawn.template_id).is_some_and(|mob| normalized(&mob.name) == name)
                })
                .min_by_key(|(map, spawn)| (map.id != player.map_id, map.planet != planet, map.id.0, spawn.template_id.0));
            if let Some((map, spawn)) = best {
                assignment.mob_id = Some(spawn.template_id);
                candidates.push((assignment, Some(map.id)));
            }
        }
    }
    candidates.sort_unstable_by_key(|(task, _)| task.template_id);
    if candidates.is_empty() {
        return None;
    }
    let index = (seed.rotate_left(32) % candidates.len() as u64) as usize;
    Some(candidates[index])
}

fn normalized(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}
