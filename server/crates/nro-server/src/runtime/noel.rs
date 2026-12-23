use super::*;
use serde::{Deserialize, Serialize};

pub(super) const ID: &str = "noel_2026";
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Schedule {
    enabled: bool,
    start_sec: u64,
    end_sec: u64,
}

impl Schedule {
    const DEFAULT: Self = Self {
        enabled: true,
        start_sec: 1797426000,
        end_sec: 1798995540,
    };
    fn validate(self) -> Result<Self, String> {
        if self.start_sec < 1_577_836_800
            || self.end_sec >= 4_102_444_800
            || self.start_sec >= self.end_sec
            || self.start_sec % 60 != 0
            || self.end_sec % 60 != 0
        {
            return Err("Chọn thời gian kết thúc sau thời gian bắt đầu (2020–2099).".to_owned());
        }
        Ok(self)
    }
    pub(super) fn active(self, now_ms: u64) -> bool {
        let sec = now_ms / 1000;
        self.enabled && sec >= self.start_sec && sec < self.end_sec.saturating_add(60)
    }
    fn path(dir: &std::path::Path) -> PathBuf {
        dir.join("noel-2026.json")
    }
    pub(super) fn load(dir: &std::path::Path) -> Self {
        let bytes = match std::fs::read(Self::path(dir)) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Self::DEFAULT,
            Err(_) => Vec::new(),
        };
        serde_json::from_slice::<Self>(&bytes)
            .ok()
            .and_then(|v| v.validate().ok())
            .unwrap_or_else(|| {
                logging::event(Level::Error, "noel", "invalid_noel_schedule", &[]);
                Self {
                    enabled: false,
                    ..Self::DEFAULT
                }
            })
    }
    fn save(self, dir: &std::path::Path) -> Result<(), String> {
        let path = Self::path(dir);
        let tmp = path.with_extension("json.tmp");
        let data = serde_json::to_vec_pretty(&self).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dir)
            .and_then(|_| std::fs::write(&tmp, data))
            .and_then(|_| std::fs::rename(tmp, path))
            .map_err(|e| format!("Không lưu được lịch Noel: {e}"))
    }
    pub(super) fn row(self, now_sec: i64) -> String {
        let now = now_sec.max(0) as u64;
        serde_json::json!({"id":ID,"name":"Noel 2026 · Săn boss, gọi Rồng Băng","enabled":self.enabled,
          "active":self.active(now*1000),"start_sec":self.start_sec,"end_sec":self.end_sec,"now_sec":now,
          "next_run_seconds":if self.enabled && now<self.start_sec {self.start_sec}else{0},
          "description":"Lịch một đợt theo giờ Việt Nam. Tắt để tạm dừng, bật lại để tiếp tục trong thời gian đã đặt."}).to_string()
    }
}
pub(crate) struct Noel {
    bosses: Mutex<[NoelSpawn; REINDEER_COUNT + 2]>,
    results: Mutex<()>,
    next_tick: AtomicU64,
    schedule: RwLock<Schedule>,
    dir: PathBuf,
}
impl Default for Noel {
    fn default() -> Self {
        Self {
            results: Mutex::new(()),
            bosses: Mutex::default(),
            next_tick: AtomicU64::new(0),
            schedule: RwLock::new(Schedule {
                enabled: false,
                ..Schedule::DEFAULT
            }),
            dir: PathBuf::new(),
        }
    }
}
impl Noel {
    #[cfg(test)]
    pub(super) fn for_testing() -> Self {
        Self {
            schedule: RwLock::new(Schedule {
                enabled: true,
                start_sec: 1577836800,
                end_sec: 4102444740,
            }),
            ..Self::default()
        }
    }
    pub(super) fn new(dir: &std::path::Path) -> Self {
        Self {
            results: Mutex::new(()),
            bosses: Mutex::default(),
            next_tick: AtomicU64::new(0),
            schedule: RwLock::new(Schedule::load(dir)),
            dir: dir.into(),
        }
    }
    pub(super) fn get(&self) -> Schedule {
        *self.schedule.read().expect("noel schedule")
    }
    pub(super) fn active(&self, now: u64) -> bool {
        self.get().active(now)
    }
    pub(super) fn update(
        &self,
        fields: &std::collections::BTreeMap<String, String>,
        dates: bool,
    ) -> Result<(), String> {
        let _results = self.results.lock().expect("noel standings");
        let mut lock = self.schedule.write().expect("noel schedule");
        let mut next = *lock;
        if dates {
            let parse = |key: &str| {
                fields
                    .get(key)
                    .and_then(|v| v.parse::<u64>().ok())
                    .ok_or_else(|| "Thiếu thời gian hợp lệ".to_owned())
            };
            next.start_sec = parse("start_sec")?;
            next.end_sec = parse("end_sec")?;
        } else {
            next.enabled = match fields.get("enabled").map(String::as_str) {
                Some("1" | "true") => true,
                Some("0" | "false") => false,
                _ => return Err("Thiếu trạng thái bật/tắt".into()),
            };
        }
        next.validate()?;
        if dates && next != *lock && self.dir.join("noel-2026-top100.json").exists() {
            return Err(
                "Đã chốt quà Top Noel 2026. Không thể thay lịch của đợt đã phát thưởng.".into(),
            );
        }
        next.save(&self.dir)?;
        *lock = next;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn noel_boundaries() {
        let s = Schedule::DEFAULT;
        assert!(!s.active(s.start_sec * 1000 - 1));
        assert!(s.active(s.start_sec * 1000));
        assert!(s.active(s.end_sec * 1000 + 59999));
        assert!(!s.active(s.end_sec * 1000 + 60000));
        assert!(
            !Schedule {
                enabled: false,
                ..s
            }
            .active(s.start_sec * 1000)
        );
        assert!(
            Schedule {
                end_sec: s.start_sec,
                ..s
            }
            .validate()
            .is_err()
        );
    }
    #[test]
    fn noel_admin_persists_and_rejects_invalid() {
        let dir = std::env::temp_dir().join(format!("nro-noel-test-{}", unix_time_nanos()));
        let n = Noel::new(&dir);
        n.update(&[("enabled".into(), "false".into())].into(), false)
            .unwrap();
        let mut args = std::collections::BTreeMap::from([
            ("start_sec".into(), "1797426120".into()),
            ("end_sec".into(), "1798995480".into()),
        ]);
        n.update(&args, true).unwrap();
        assert!(!Noel::new(&dir).get().enabled);
        args.insert("start_sec".into(), "1798995480".into());
        assert!(n.update(&args, true).is_err());
        assert_eq!(Noel::new(&dir).get().start_sec, 1797426120);
        n.update(&[("enabled".into(), "true".into())].into(), false)
            .unwrap();
        assert!(Noel::new(&dir).active(1797426120000));
        std::fs::remove_file(Schedule::path(&dir)).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
use nro_data::noel::*;
pub(super) fn daily(p: &mut PlayerSnapshot, now: u64) -> &mut nro_domain::NoelProgress {
    let n = &mut p.item_time.noel;
    let day = super::daily_tasks::day_at(now);
    if n.day != day {
        n.day = day;
        n.balls = [0; 7];
        n.candies = 0;
        n.hard_today = 0;
        n.free_wish = false;
        n.npc_gifts = 0;
    }
    n
}
pub(super) fn take(p: &mut PlayerSnapshot, id: i16, mut amount: i64) -> Result<(), String> {
    if p.inventory
        .iter()
        .filter(|i| i.template_id.0 == id)
        .map(|i| i.quantity)
        .sum::<i64>()
        < amount
    {
        return Err("Chưa đủ vật phẩm yêu cầu.".into());
    }
    for item in p.inventory.iter_mut().filter(|i| i.template_id.0 == id) {
        let used = amount.min(item.quantity);
        item.quantity -= used;
        amount -= used;
        if amount == 0 {
            break;
        }
    }
    p.inventory.retain(|i| i.quantity > 0);
    Ok(())
}
pub(super) fn give(
    c: &GameCatalog,
    p: &mut PlayerSnapshot,
    id: i16,
    q: i64,
    options: Vec<ItemOption>,
    now: u64,
) -> Result<(), String> {
    let template_id = ItemTemplateId(id);
    let t = c
        .items
        .get(&template_id)
        .ok_or_else(|| format!("Thiếu mẫu vật phẩm {id}"))?;
    let max = if (1166..=1169).contains(&id) {
        99
    } else {
        i64::from(i32::MAX)
    };
    EconomyService::deliver_item(
        p,
        InventoryItem {
            template_id,
            quantity: q,
            options,
            created_at_ms: now,
        },
        t.is_up_to_up,
        max,
    )
    .map(|_| ())
    .map_err(|_| "Hành trang không đủ chỗ. Hãy dọn thêm ô trống.".to_owned())
}
pub(super) fn score_boss(id: i32) -> bool {
    matches!(
        id,
        -163 | -157 | -158 | -366 | -203 | -186 | -183 | -136 | -135 | -101 | -100
    )
}
fn private_drop(id: i16, quantity: i32) -> RolledLiveDrop {
    RolledLiveDrop {
        template_id: ItemTemplateId(id),
        quantity,
        options: Vec::new(),
        public: false,
    }
}
pub(super) fn boss_drops(id: i32, seed: u64, drops: &mut Vec<RolledLiveDrop>) {
    if seed % 5 == 0 {
        drops.push(private_drop(CAPSULE, 1));
    }
    if score_boss(id) {
        if (seed >> 15) % 2 == 0 {
            drops.push(private_drop(BAG, 1));
        }
        if (seed >> 32) % 2 == 0 {
            drops.push(private_drop(CARD, 1));
        }
        if id == -158 && (seed >> 47) % 2 == 0 {
            drops.push(private_drop(CANDY, 5));
        }
    }
}
pub(super) fn mob_drops(p: &PlayerSnapshot, now: u64, seed: u64, drops: &mut Vec<RolledLiveDrop>) {
    let n = p.item_time.noel;
    let today = n.day == super::daily_tasks::day_at(now);
    let star = ((seed >> 32) % 7) as usize;
    if seed % 10000 < if n.detector_until > now { 100 } else { 50 }
        && (!today || n.balls[star] < 50)
    {
        drops.push(private_drop(FIRST + star as i16, 1));
    }
    if (seed >> 16) % 100 < 10 && (!today || n.candies < 999) {
        drops.push(private_drop(CANDY, 1));
    }
}
pub(super) fn hard_task(c: &GameCatalog, p: &mut PlayerSnapshot, now: u64) -> Result<bool, String> {
    let n = daily(p, now);
    n.hard_total = n.hard_total.saturating_add(1);
    n.hard_today = n.hard_today.saturating_add(1);
    let reward = n.hard_total % 3 == 0;
    if reward {
        give(c, p, CAPSULE, 1, vec![], now)?;
    }
    Ok(reward)
}
pub(super) fn pickup(p: &mut PlayerSnapshot, id: i16, q: i32, now: u64) -> Result<(), String> {
    if !(FIRST..=931).contains(&id) && id != CANDY {
        return Ok(());
    }
    let n = daily(p, now);
    if id == CANDY {
        if q <= 0 || q > i32::from(999u16.saturating_sub(n.candies)) {
            return Err("Hôm nay chỉ nhặt tối đa 999 kẹo.".into());
        }
        n.candies += q as u16;
    } else {
        let value = &mut n.balls[(id - FIRST) as usize];
        if q <= 0 || q > i32::from(50u8.saturating_sub(*value)) {
            return Err("Hôm nay bạn đã nhặt đủ 50 viên loại sao này.".into());
        }
        *value += q as u8;
    }
    Ok(())
}
impl RuntimeHandler {
    pub(super) fn noel_change(
        &self,
        session: SessionContext,
        change: impl FnOnce(&GameCatalog, &mut PlayerSnapshot, u64) -> Result<String, String>,
    ) -> Vec<Message> {
        self.noel_transaction(session, true, change)
    }
    fn noel_transaction(
        &self,
        session: SessionContext,
        during_event: bool,
        change: impl FnOnce(&GameCatalog, &mut PlayerSnapshot, u64) -> Result<String, String>,
    ) -> Vec<Message> {
        let c = self.catalog();
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let Some(SessionState::Active(stored)) = sessions.get_mut(&session.id) else {
            return Vec::new();
        };
        let now = unix_time_millis();
        if during_event && !self.noel.active(now) {
            return Self::notice("Sự kiện Noel chưa mở hoặc đã kết thúc.");
        }
        let mut p = stored.as_ref().clone();
        let before = p.item_time.noel;
        let before_equipment = p.equipment.clone();
        daily(&mut p, now);
        let msg = match change(&c, &mut p, now) {
            Ok(msg) => msg,
            Err(e) => return Self::notice(&e),
        };
        super::shop_inventory::compact_shop_bag(&mut p);
        let has_buff = before.buffs != p.item_time.noel.buffs;
        let equipment_changed = before_equipment != p.equipment;
        let collection_bonus_changed =
            before.collection_stat_percent() != p.item_time.noel.collection_stat_percent()
                || before.collection_crit_damage_percent()
                    != p.item_time.noel.collection_crit_damage_percent();
        let stats_changed = has_buff || equipment_changed || collection_bonus_changed;
        if equipment_changed {
            p.setup_clothes();
        }
        if stats_changed {
            p.refresh_derived_vitals_at(now);
        }
        if let Err(e) = p.validate() {
            return Self::notice(&e.to_string());
        }
        let Ok(bag) = encode_item_bag_update(&c, &p) else {
            return Self::notice("Không cập nhật được hành trang.");
        };
        let body_msg = if equipment_changed {
            encode_item_body_update(&c, &p).ok()
        } else {
            None
        };
        stored.replace_dirty(p.clone());
        drop(sessions);
        self.update_player_ranking_snapshot(&p);
        let mut out = vec![
            bag,
            nro_services::encode_currency(&p, self.client_version(session.id)),
        ];
        if let Some(body) = body_msg {
            out.push(body);
        }
        if stats_changed {
            let _ = self.sync_technique_player(&p);
            out.extend([encode_player_stats(&p), encode_player_hp(&p)]);
        }
        if has_buff || before.detector_until != p.item_time.noel.detector_until {
            let mut scheduled = self.scheduled.lock().expect("scheduled state");
            for st in active_timed_item_states(&p, now) {
                if matches!(st.state_key, TimedItemStateKey::Noel(_)) {
                    scheduled.timed_item_expiries.insert(
                        (session.id, st.state_key),
                        PendingTimedItemExpiry {
                            session,
                            state_key: st.state_key,
                            icon_id: st.icon_id,
                            completes_at: Instant::now() + Duration::from_millis(st.remaining_ms),
                        },
                    );
                    out.push(encode_item_time(st.icon_id, st.remaining_ms));
                }
            }
        }
        if !before.has_ice_ring() && p.item_time.noel.has_ice_ring() {
            let aura = nro_services::encode_player_aura(&c, &p);
            for (receiver, _) in self.visible_player_senders(&p) {
                self.send_session_messages(receiver, vec![aura.clone()], "noel_ice_ring");
            }
            out.push(aura);
        }
        out.extend(Self::notice(&msg));
        out
    }
    pub(super) fn noel_open_gear(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
        id: i16,
        choice: usize,
    ) -> Vec<Message> {
        if id == 1559 && choice != 0 {
            return Vec::new();
        }
        self.noel_transaction(session, false, |c, p, now| {
            if !matches!(id, 1536 | 1559)
                || nro_services::selected_bag_item_template_id(p, selection).ok()
                    != Some(ItemTemplateId(id))
            {
                return Err("Hãy chọn lại Capsule trong hành trang.".into());
            }
            let planet = gender_code(p.gender) as u8;
            let count = if planet == 1 { 4 } else { 3 };
            let seed = self.next_drop_entropy();
            let set = if id == 1559 {
                ((seed >> 12) % count) as u8
            } else if choice < count as usize {
                choice as u8
            } else {
                return Err("Đã hủy.".into());
            };
            let destroy = id == 1559 && seed % 2 == 0;
            let (reward, options) = nro_services::noel_gear(
                c,
                planet,
                destroy,
                ((seed >> 24) % 5) as usize,
                Some(set),
                seed,
            )
            .map_err(|e| e.to_string())?;
            take(p, id, 1)?;
            give(c, p, reward, 1, options, now)?;
            Ok(format!(
                "Bạn nhận {} có Set Kích Hoạt.",
                c.items[&ItemTemplateId(reward)].name
            ))
        })
    }
    pub(super) fn noel_item(&self, session: SessionContext, id: i16) -> Vec<Message> {
        self.noel_item_with_seed(session, id, self.next_drop_entropy())
    }

    pub(super) fn noel_item_with_seed(
        &self,
        session: SessionContext,
        id: i16,
        seed: u64,
    ) -> Vec<Message> {
        self.noel_change(session, |c, p, now| {
            take(p, id, 1)?;
            match id {
                CAPSULE => {
                    for i in FIRST..=931 {
                        give(c, p, i, 1, vec![], now)?;
                    }
                    Ok("Bạn nhận trọn bộ 7 viên Ngọc Rồng Băng. Dùng viên 1 sao để ước!".into())
                }
                1166..=1169 => {
                    let i = (id - 1166) as usize;
                    let deadline = &mut p.item_time.noel.buffs[i];
                    if *deadline > now {
                        return Err("Món ăn này vẫn còn hiệu lực.".into());
                    }
                    *deadline = now + 1_200_000;
                    Ok(format!(
                        "{} trong 20 phút.",
                        ["+10% HP", "+10% giáp", "+10% sức đánh", "+5% chí mạng"][i]
                    ))
                }
                1115 => {
                    if p.item_time.noel.detector_until > now {
                        return Err("Máy dò vẫn đang hoạt động.".into());
                    }
                    p.item_time.noel.detector_until = now + 3_600_000;
                    Ok(
                        "Máy dò hoạt động thêm 60 phút, tăng gấp đôi tỷ lệ rơi Ngọc Rồng Băng."
                            .into(),
                    )
                }
                BAG => {
                    p.item_time.noel.scores[1] = p.item_time.noel.scores[1].saturating_add(1);
                    let gift = if seed % 10 == 0 { CAPSULE } else { CANDY };
                    give(c, p, gift, if gift == CANDY { 5 } else { 1 }, vec![], now)?;
                    Ok(format!(
                        "Bạn nhận {} và 1 điểm Túi Quà Noel.",
                        c.items[&ItemTemplateId(gift)].name,
                    ))
                }
                CHEST | GIFT_BOX => open_noel_gift(c, p, id, now, seed),
                _ => Err("Vật phẩm này dùng ở NPC sự kiện.".into()),
            }
        })
    }
}

fn open_noel_gift(
    c: &GameCatalog,
    p: &mut PlayerSnapshot,
    id: i16,
    now: u64,
    seed: u64,
) -> Result<String, String> {
    let is_special_gift = id == GIFT_BOX;
    if is_special_gift {
        give(c, p, 457, GIFT_BOX_GOLD_BARS, vec![], now)?;
    }
    let roll = seed % 100;
    let costume_chance = if is_special_gift {
        GIFT_BOX_COSTUME_CHANCE
    } else {
        COSTUME_CHANCE
    };
    let bar_prefix = if is_special_gift {
        format!("{GIFT_BOX_GOLD_BARS} Thỏi Vàng + ")
    } else {
        String::new()
    };
    if roll < costume_chance {
        // Quotient and remainder keep the seven costumes equally likely on a hit.
        let costume = FIRST_COSTUME + ((seed / 100) % COSTUME_NAMES.len() as u64) as i16;
        let mut rng = crate::boss_rewards::RewardRng::from_seed(seed);
        let options = crate::custom_world_bosses::roll_special_costume_options(&mut rng);
        let duration = options.iter().find(|o| o.option_id == 93)
            .map_or_else(|| "vĩnh viễn".to_owned(), |o| format!("{} ngày", o.param));
        give(c, p, costume, 1, options, now)?;
        let bit = 1u8 << (costume - FIRST_COSTUME);
        let n = &mut p.item_time.noel;
        let is_new = n.costume_mask & bit == 0;
        n.costume_mask |= bit;
        let count = n.collection_count();
        let status = if !is_new {
            n.dup_points = n.dup_points.saturating_add(1);
            format!(
                "Trụ Cột trùng! +1 Tinh Hoa Trụ Cột (hiện có {}). Bộ sưu tập {count}/7.",
                n.dup_points
            )
        } else if n.collection_complete() {
            "Đủ 7/7 Trụ Cột! Kích hoạt nội tại +10% HP/KI/SĐ, +5% STCM & Vòng Băng Tuyết. Đến Bà Hạt Mít chọn 1 bộ VIP vĩnh viễn!".into()
        } else if count == 5 {
            "Trụ Cột mới! Bộ sưu tập 5/7 • Kích hoạt nội tại +6% HP/KI/SĐ vĩnh viễn!".into()
        } else if count == 3 {
            "Trụ Cột mới! Bộ sưu tập 3/7 • Kích hoạt nội tại +3% HP/KI/SĐ vĩnh viễn!".into()
        } else {
            format!("Trụ Cột mới! Bộ sưu tập {count}/7.")
        };
        return Ok(format!(
            "Bạn nhận {bar_prefix}{} ({duration}), +30% sức đánh, HP, KI và 5 chỉ số ngẫu nhiên. {status}",
            c.items[&ItemTemplateId(costume)].name,
        ));
    }
    // CHEST: 10% Pico + 80% food; GIFT_BOX (special): 15% Goku Noel + 10% snowflake + 25% food.
    let gift = match (id, roll - costume_chance) {
        (CHEST, 0..=9) => 923,
        (GIFT_BOX, 0..=14) => 922,
        (GIFT_BOX, 15..=24) => 745,
        _ => 1166 + ((seed >> 12) % 4) as i16,
    };
    let mut options = Vec::new();
    if matches!(gift, 922 | 923) {
        options.extend([50, 77, 103].map(|option_id| ItemOption { option_id, param: 30 }));
    }
    if matches!(gift, 922 | 923 | 745) && (seed >> 20) % 20 != 0 {
        options.push(ItemOption { option_id: 93, param: 7 });
    }
    give(c, p, gift, 1, options, now)?;
    Ok(format!(
        "Bạn nhận {bar_prefix}{}.",
        c.items[&ItemTemplateId(gift)].name
    ))
}

const REINDEER_COUNT: usize = 10;
const FIRST_EXTRA_REINDEER: i32 = -4_001_001;
#[derive(Clone, Copy, Default)]
struct NoelSpawn {
    location: Option<ZoneKey>,
    respawn_at: Option<u64>,
}

fn boss_slot(index: usize) -> (i32, i32, &'static [i16]) {
    match index {
        0 => (-157, -157, &[18, 33, 37]),
        1 => (-158, -158, &[33, 29, 37]),
        _ => {
            let id = if index == 2 { -163 } else { FIRST_EXTRA_REINDEER - (index as i32 - 3) };
            (id, -163, &[0, 7, 14, 42, 43, 44])
        }
    }
}
impl Noel {
    pub(super) fn mark_reindeer_death(&self, id: i32, zone: ZoneKey, now: u64) {
        let mut state = self.bosses.lock().expect("noel bosses");
        for (index, slot) in state.iter_mut().enumerate().skip(2) {
            if boss_slot(index).0 == id && slot.location == Some(zone) {
                slot.respawn_at.get_or_insert(now.saturating_add(60_000));
                break;
            }
        }
    }
}
impl RuntimeHandler {
    pub(super) fn tick_noel(&self, now: u64) {
        let active = self.noel.active(now);
        if self.noel.next_tick.load(Ordering::Relaxed) > now {
            return;
        }
        self.noel
            .next_tick
            .store(now.saturating_add(1000), Ordering::Relaxed);
        if self.catalog().noel_active != active {
            self.switch_noel_maps(active);
        }
        let mut state = self.noel.bosses.lock().expect("noel bosses");
        for i in 0..state.len() {
            let (boss_id, canonical_id, maps) = boss_slot(i);
            let respawning = state[i].respawn_at.is_some_and(|deadline| now >= deadline);
            if active == state[i].location.is_some() && !respawning {
                continue;
            }
            match self.world.execute(WorldCommand::RemoveBoss { boss_id }) {
                Ok(response) => self.dispatch_world_response(&response),
                Err(nro_world::WorldError::BossNotFound(_)) => {}
                Err(_) => continue,
            }
            if !active {
                state[i] = NoelSpawn::default();
                if canonical_id != boss_id {
                    self.scheduled.lock().expect("scheduled runtime state").world_boss_instances.remove(&boss_id);
                }
                continue;
            }
            let spawn = (|| -> Result<ZoneKey, String> {
                let catalog = self.catalog();
                let mut definition = duplicate_legacy_boss_definition(&catalog, canonical_id, boss_id)?;
                definition.canonical_id = Some(canonical_id);
                let maps = maps
                    .iter()
                    .copied()
                    .map(MapId)
                    .filter(|id| catalog.maps.contains_key(id))
                    .collect::<Vec<_>>();
                if maps.is_empty() {
                    return Err("missing Noel maps".into());
                }
                // Sample without replacement across the event maps and their public zones.
                let mut choices = Vec::new();
                for &map_id in &maps {
                    for z in 0..catalog.maps[&map_id].zones {
                        let key = ZoneKey { map_id, zone_id: ZoneId(z) };
                        if !state.iter().any(|slot| slot.location == Some(key)) {
                            choices.push(key);
                        }
                    }
                }
                if choices.is_empty() {
                    return Err("no free Noel zones".into());
                }
                let location = choices[(self.next_drop_entropy() as usize) % choices.len()];
                let map_id = location.map_id;
                if canonical_id != boss_id {
                    self.register_world_boss_instances([(boss_id, canonical_id)].into_iter().collect());
                }
                definition.zone_01_spawn_disabled = false;
                for phase in &mut definition.phases {
                    phase.candidate_map_ids = maps.clone();
                    phase.map_id = map_id;
                    // The event timer relocates killed reindeer at 60s. The world timer
                    // remains a fallback for deaths outside the regular combat flow.
                    phase.respawn_delay_ms = if canonical_id == -163 { 65_000 } else { 300_000 };
                    phase.appear_type = nro_world::WorldBossAppearType::Default;
                }
                self.world
                    .execute(WorldCommand::RegisterBoss { definition })
                    .map_err(|e| e.to_string())?;
                let result = self
                    .world
                    .execute(WorldCommand::SpawnBoss {
                        boss_id,
                        map_id,
                        preferred_zone: Some(location.zone_id),
                        position: None,
                    })
                    .map_err(|e| e.to_string())?;
                self.dispatch_world_response(&result);
                Ok(location)
            })();
            match spawn {
                Ok(location) => state[i] = NoelSpawn { location: Some(location), respawn_at: None },
                Err(e) => {
                    self.noel.next_tick.store(now + 10000, Ordering::Relaxed);
                    logging::event(
                        Level::Warn,
                        "noel",
                        "boss_spawn_failed",
                        &[("id", boss_id.to_string()), ("error", e)],
                    );
                }
            }
        }
    }
}
pub(super) fn boss_bonus(
    c: &GameCatalog,
    p: &mut PlayerSnapshot,
    id: i32,
    now: u64,
    seed: u64,
) -> String {
    if !score_boss(id) {
        return String::new();
    }
    let inc = if std::env::var("NRO_SERVER_ID").as_deref() != Ok("15")
        && (1798045500..1798218000).contains(&(now / 1000))
    {
        3
    } else {
        1
    };
    let n = &mut p.item_time.noel;
    n.boss_points = n.boss_points.saturating_add(inc);
    let mut msg = format!("+{inc} điểm săn boss Noel (tổng {}).", n.boss_points);
    if matches!(id, -163 | -157) && p.inventory.iter().any(|x| x.template_id.0 == EMPTY_BAG) {
        let mut next = p.clone();
        let q = 1 + (seed % 3) as i64;
        if take(&mut next, EMPTY_BAG, 1)
            .and_then(|_| give(c, &mut next, 457, q, vec![], now))
            .is_ok()
        {
            *p = next;
            msg.push_str(&format!(" Đổi 1 túi lấy {q} thỏi vàng."));
        } else {
            msg.push_str(" Túi được giữ lại vì hành trang đầy.");
        }
    }
    msg
}
pub(super) const ICE: u8 = 5;
pub(super) fn dragon_kind(star: u8) -> u8 {
    match star {
        ICE => 2,
        SHENRON_PUMPKIN_STAR => 1,
        _ => 0,
    }
}
pub(super) fn wish_page(page: u8) -> &'static [&'static str] {
    match page {
        0 => &[
            "Cải trang\nNoel 7 ngày",
            "Tuần Lộc Nhí\n7 ngày",
            "Phượng Hoàng\nBăng 7 ngày",
            "Găng +1\ntối đa 7",
            "Ước khác",
        ],
        1 => &[
            "Đổi 1 chiêu\nđệ tử",
            "Đổi cả\nchiêu 2, 3",
            "Sao pha lê\n10%",
            "Quay lại",
        ],
        2 => &["Goku Noel", "Pico Noel", "Ca Đíc Noel", "Quay lại"],
        3 => &[
            "Đổi chiêu 1",
            "Đổi chiêu 2",
            "Đổi chiêu 3",
            "Đổi chiêu 4",
            "Quay lại",
        ],
        4 => &[
            "Vàng\n10% vàng",
            "Lục\n10% TNSM",
            "Đỏ\n10% hút HP",
            "Tiếp theo",
            "Quay lại",
        ],
        5 => &[
            "Lam\n10% hút KI",
            "Hồng\n10% phản đòn",
            "Trắng\n10% TNSM đệ",
            "Quay lại",
        ],
        _ => &[],
    }
}
pub(super) fn wish_next(page: u8, i: usize) -> Option<u8> {
    match (page, i) {
        (0, 0) => Some(2),
        (0, 4) | (3, 4) | (4, 4) => Some(1),
        (1, 0) => Some(3),
        (1, 2) | (5, 3) => Some(4),
        (1, 3) | (2, 3) => Some(0),
        (4, 3) => Some(5),
        _ => None,
    }
}
fn reroll_slot(
    c: &GameCatalog,
    p: &mut PlayerSnapshot,
    slot: usize,
    seed: u64,
) -> Result<(), String> {
    let pet = p.pet.as_mut().ok_or("Bạn chưa có đệ tử.")?;
    let current_id = pet
        .skills
        .get(slot)
        .filter(|s| s.point > 0)
        .map(|s| s.template_id)
        .ok_or("Chiêu này chưa mở.")?;
    let other_slot_id = |other: usize| {
        pet.skills
            .get(other)
            .filter(|s| s.point > 0)
            .map(|s| s.template_id)
    };
    let is_admin = nro_domain::is_admin_pet_type(pet.type_pet);
    let pool: &[i16] = match slot {
        0 if is_admin => &[0, 2, 4, 17, 9],
        0 => &[0, 2, 4],
        1 => &[1, 3, 5],
        2 => &[6, 8, 9],
        3 => &[13, 12, 19],
        _ => return Err("Ô chiêu không hợp lệ.".into()),
    };
    let conflict_id = match slot {
        0 => other_slot_id(2),
        2 => other_slot_id(0),
        _ => None,
    };
    let choices = pool
        .iter()
        .copied()
        .map(SkillTemplateId)
        .filter(|k| {
            *k != current_id
                && conflict_id != Some(*k)
                && c.skill_level_any_class(*k, 1).is_some()
        })
        .collect::<Vec<_>>();
    if choices.is_empty() {
        return Err("Chưa có chiêu khác cho ô này.".into());
    }
    pet.skills[slot] = LearnedSkill {
        template_id: choices[seed as usize % choices.len()],
        point: 1,
        last_used_at_ms: 0,
        current_level: 0,
    };
    Ok(())
}
pub(super) fn ice_wish(
    c: &GameCatalog,
    p: &mut PlayerSnapshot,
    page: u8,
    w: u8,
    now: u64,
    seed: u64,
) -> Result<String, String> {
    let label = wish_page(page)
        .get(w as usize)
        .ok_or("Điều ước không hợp lệ.")?;
    for i in FIRST..=931 {
        take(p, i, 1).map_err(|_| "Hãy mang đủ 7 viên Ngọc Rồng Băng để ước.")?;
    }
    match (page, w) {
        (0, 1 | 2) | (2, 0..=2) => {
            let id = if page == 2 {
                922 + i16::from(w)
            } else if w == 1 {
                936
            } else {
                1443
            };
            give(
                c,
                p,
                id,
                1,
                vec![ItemOption {
                    option_id: 93,
                    param: 7,
                }],
                now,
            )?;
        }
        (0, 3) => upgrade_shenron_glove(&mut p.equipment)?,
        (1, 1) => {
            reroll_slot(c, p, 1, seed)?;
            reroll_slot(c, p, 2, seed.rotate_left(13))?;
        }
        (3, 0..=3) => reroll_slot(c, p, w as usize, seed)?,
        (4 | 5, 0..=2) => {
            let (id, opt) = [
                (1431, 100),
                (1432, 101),
                (1426, 95),
                (1427, 96),
                (1428, 97),
                (1434, 160),
            ][usize::from(page - 4) * 3 + usize::from(w)];
            give(
                c,
                p,
                id,
                1,
                vec![ItemOption {
                    option_id: opt,
                    param: 10,
                }],
                now,
            )?;
        }
        _ => return Err("Hãy chọn điều ước.".into()),
    }
    super::shop_inventory::compact_shop_bag(p);
    Ok(format!(
        "Rồng Băng đã thực hiện điều ước: {}",
        label.replace('\n', " ")
    ))
}
pub(super) const CHI: i16 = 79;
const BOARDS: [&str; 3] = ["Hộp Kẹo", "Túi Quà", "Thiệp"];
fn time_limit(days: i32) -> Vec<ItemOption> {
    vec![ItemOption {
        option_id: 93,
        param: days,
    }]
}
impl RuntimeHandler {
    pub(super) fn noel_menu(
        &self,
        session: SessionContext,
        p: &PlayerSnapshot,
        npc: NpcTemplateId,
        page: u8,
    ) -> Vec<Message> {
        if !self.noel.active(unix_time_millis()) {
            return Self::notice("Sự kiện Noel đang đóng.");
        }
        let n = p.item_time.noel;
        let summary = format!(
            "Noel 2026 • Bạn có {} điểm boss\nHộp Kẹo {} • Túi Quà {} • Thiệp {}\nĐã làm {} nhiệm vụ siêu khó trong sự kiện.",
            n.boss_points, n.scores[0], n.scores[1], n.scores[2], n.hard_total
        );
        let (prompt,labels):(_,Vec<&str>)=match (npc.0,page) {
            (CHI,0)=>(summary,vec!["Cửa hàng","Gửi 1 thiệp","Xếp hạng","Xin kẹo"]),
            (CHI,3)=>(summary,vec!["Hộp Kẹo","Túi Quà","Thiệp","Quay lại"]),
            (39,0)=>(summary,vec!["Santa","Cửa hàng\nNoel","Xin kẹo"]),
            (21,0)=>("Dùng 99 kẹo, 1 Gói Quà, 3 Dây Kim Tuyến để làm 1 Hộp Kẹo Đặc Biệt. Đổi mỗi hộp được +10 điểm Hộp Kẹo và 1 Hộp Quà Giáng Sinh (mở ra 10 Thỏi Vàng + 50% Cải trang Trụ Cột).".into(),vec!["Chức năng\nthường","Gói kẹo","Đổi hộp","Ước Noel","Xin kẹo","Sưu tập\nTrụ Cột"]),
            (21,1)=>("Làm 5 nhiệm vụ siêu khó trong ngày để được 1 lần ước miễn phí.".into(),vec!["Ước miễn phí","Ước 50 ngọc","Quà 8 sao\n& Top","Quay lại"]),
            (13,0)=>(summary,vec!["Quy Lão","Đổi điểm","Xin kẹo"]),
            _=>return Vec::new(),
        };
        let Ok(msg) = encode_npc_menu(npc, &prompt, labels) else {
            return Self::notice("Không mở được menu Noel.");
        };
        self.open_npc_menus.lock().expect("npc menus").insert(
            session.id,
            OpenNpcMenu {
                map: p.map_id,
                npc,
                context: OpenNpcMenuContext::Noel(page),
            },
        );
        vec![msg]
    }
    pub(super) fn noel_select(
        &self,
        session: SessionContext,
        p: &PlayerSnapshot,
        npc: NpcTemplateId,
        page: u8,
        sel: usize,
    ) -> Vec<Message> {
        if npc.0 == 21 && page >= 6 {
            return self.noel_prize_select(session, p, page, sel);
        }
        if !self.noel.active(unix_time_millis()) {
            return Self::notice("Noel đang đóng. Hãy mở lại menu.");
        }
        let action = (npc.0, page, sel);
        match action {
            (13 | 21 | 39, 0, 0) => return self.open_npc_menu_inner(session, npc.0, false),
            (CHI, 0, 0) => {
                return self.handle_open_delegated_shop(session, p, nro_data::noel::NOEL_CHICHI_SHOP_ID);
            }
            (39, 0, 1) => {
                return self.handle_open_delegated_shop(session, p, nro_data::noel::NOEL_SANTA_SHOP_ID);
            }
            (13, 0, 1) => {
                return self.handle_open_delegated_shop(session, p, nro_data::noel::NOEL_POINTS_SHOP_ID);
            }
            (21, 0, 3) => return self.noel_menu(session, p, npc, 1),
            (21, 0, 5) => return self.noel_prize_menu(session, p, 9),
            (CHI, 0, 2) => return self.noel_menu(session, p, npc, 3),
            (21, 1, 2) => return self.noel_prize_menu(session, p, 6),
            (CHI, 3, 3) | (21, 1, 3) => return self.noel_menu(session, p, npc, 0),
            (CHI, 3, 0..=2) => {
                let state = self.live_ops.read();
                let mut list = state
                    .ranking_stats
                    .iter()
                    .filter(|(_, v)| v.noel[sel] > 0)
                    .collect::<Vec<_>>();
                list.sort_by_key(|(id, v)| (std::cmp::Reverse(v.noel[sel]), **id));
                let mut title = format!("Top {} • {} người", BOARDS[sel], list.len());
                let close = self.noel.get().end_sec;
                let local = close.saturating_add(7 * 3600);
                title.push_str(&format!(
                    "\nChốt sau {} phút, hết {:02}h{:02} (giờ Việt Nam).",
                    close
                        .saturating_add(60)
                        .saturating_sub(unix_time_millis() / 1000)
                        .div_ceil(60),
                    (local / 3600) % 24,
                    (local / 60) % 60
                ));
                for (i, (_, v)) in list.iter().take(10).enumerate() {
                    title.push_str(&format!(
                        "\n{}. {} — {} điểm",
                        i + 1,
                        v.player_name,
                        v.noel[sel]
                    ));
                }
                return Self::notice(&title);
            }
            _ => {}
        }
        self.noel_change(session,|c,next,now|{
            let seed=self.next_drop_entropy();
            match action{
                (21,0,1)=>{
                    take(next,CANDY,99)?;take(next,1170,1)?;take(next,1462,3)?;
                    give(c,next,CANDY_BOX,1,vec![],now)?;
                    return Ok("Đã gói 1 Hộp Kẹo Giáng Sinh. Chọn Đổi hộp để tính điểm.".into())
                }
                (21,0,2)|(CHI,0,1)=>{
                    let k=if npc.0==21{0}else{2};
                    take(next,if k==0{CANDY_BOX}else{CARD},1)?;
                    if k==0{give(c,next,GIFT_BOX,1,vec![],now)?;}
                    let add=if k==0{CANDY_BOX_EVENT_POINTS}else{1};
                    let points=&mut next.item_time.noel.scores[k];
                    *points=points.saturating_add(add);
                    if k==0 {
                        return Ok(format!("Đổi Hộp Kẹo Đặc Biệt thành công! Nhận +{add} điểm Hộp Kẹo (tổng {points}) và 1 Hộp Quà Giáng Sinh (mở ra {GIFT_BOX_GOLD_BARS} Thỏi Vàng + 50% Trụ Cột)."));
                    }
                    return Ok(format!("Bạn đã có {} điểm {}.",points,BOARDS[k]))
                }
                (21,1,0|1)=>{
                    if sel==0{
                        let n=&mut next.item_time.noel;
                        if n.hard_today<5||n.free_wish{return Err("Chưa đủ 5 nhiệm vụ siêu khó hoặc đã dùng lượt miễn phí hôm nay.".into())}
                        n.free_wish=true;
                    }else{
                        if next.gems<50{return Err("Cần 50 ngọc.".into())}next.gems-=50;
                    }
                    let gift=if seed%100<5{1467}else if sel==1{1166+((seed>>16)%4) as i16}else{CANDY};
                    give(c,next,gift,if gift==CANDY{10}else{1},if gift==1467 && (seed>>20)%20!=0{time_limit(7)}else{vec![]},now)?;
                    return Ok(format!("Bạn nhận {}.",c.items[&ItemTemplateId(gift)].name))
                }
                (39,0,2)|(13,0,2)|(21,0,4)|(CHI,0,3)=>{
                    if next.power<=10_000_000_000 || !next.equipment.iter().any(|i|i.slot==5 && matches!(i.template_id.0,824..=827|922..=924|937|1155..=1157|1424|1436|FIRST_COSTUME..=LAST_COSTUME)){
                        return Err("Cần trên 10 tỷ sức mạnh và đang mặc cải trang Noel.".into())
                    }
                    let flag=1u64<<match npc.0{13=>0,21=>1,39=>2,_=>3};
                    if next.item_time.noel.npc_gifts&flag!=0{return Err("Bạn đã nhận kẹo ở đây hôm nay.".into())}
                    next.item_time.noel.npc_gifts|=flag;
                    give(c,next,CANDY,5,vec![],now)?;
                    return Ok("Tặng bạn 5 Kẹo Giáng Sinh!".into())
                }
                _=>Err("Lựa chọn không hợp lệ.".into())
            }
        })
    }
}

impl RuntimeHandler {
    fn switch_noel_maps(&self, active: bool) {
        let catalog = self.catalog();
        let spawns = SNOW_MAPS
            .iter()
            .filter_map(|id| {
                let map = catalog.maps.get(&MapId(*id))?;
                let spawn = snow_spawn(map)?;
                Some((
                    map.id,
                    map.mob_spawns.len() as i16,
                    spawn.position,
                    spawn.max_hp,
                    spawn.level,
                ))
            })
            .collect();
        if self
            .world
            .execute(WorldCommand::NoelMobs { spawns, active })
            .is_err()
        {
            return;
        }
        drop(catalog);
        {
            let mut guard = self.catalog_store.write().expect("catalog lock");
            Arc::make_mut(&mut *guard).noel_active = active;
        }
        let viewers = {
            let sessions = self.sessions.lock().expect("session state");
            sessions
                .active_players()
                .into_iter()
                .filter(|p| {
                    p.map_id.0 == 5 || (SNOW_MAPS.contains(&p.map_id.0) && p.zone_id.0 >= 2)
                })
                .filter_map(|p| Some((sessions.session_for_player(p.id)?, p.clone())))
                .collect::<Vec<_>>()
        };
        for (id, p) in viewers {
            let session = SessionContext {
                id,
                peer_addr: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
            };
            if self
                .active_player(id)
                .is_some_and(|at| at.id == p.id && at.map_id == p.map_id && at.zone_id == p.zone_id)
            {
                self.send_session_messages(
                    id,
                    self.map_arrival_messages(session, &p),
                    "noel_map_change",
                );
            }
        }
        self.broadcast_global_notice(
            if active {
                "Noel 2026 đã mở! Gặp Chi Chi ở Đảo Kamê, hạ Người Tuyết từ khu 2 trở lên."
            } else {
                "Sự kiện Noel đang đóng."
            },
            None,
        );
    }
}

include!("noel_rewards.rs");
