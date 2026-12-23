// The standing and all pending entitlements are kept even for offline players.
#[derive(Debug, Serialize, Deserialize)]
struct Winner {
    player_id: i64,
    name: String,
    board: usize,
    rank: usize,
    score: u32,
    pending: Vec<(String, u32)>,
}

fn tier(rank: usize) -> usize {
    match rank {
        1 => 0,
        2 => 1,
        3 => 2,
        4..=10 => 3,
        11..=50 => 4,
        _ => 5,
    }
}
fn top_bonus(board: usize, rank: usize, points: u32) -> bool {
    rank == 1
        && match board {
            1 => points >= 21000,
            2 => points >= 41250,
            _ => false,
        }
}
fn pending_rewards(board: usize, rank: usize, score: u32) -> Vec<(String, u32)> {
    let tier = tier(rank);
    let mut rewards = Vec::new();
    let mut add = |name: &str, amount: u32| {
        if amount > 0 {
            rewards.push((name.to_owned(), amount));
        }
    };
    if board != 1 {
        add("Khóa chỉ số 1 Bông Tai cấp 3", [10, 5, 2, 0, 0, 0][tier]);
        add(
            "Mảnh Capsule Vỡ",
            if board == 0 {
                [0, 0, 0, 250, 100, 20][tier]
            } else {
                [0, 0, 0, 100, 20, 0][tier]
            },
        );
    }
    if rank == 1 || board == 1 && rank <= 3 {
        add("Bông Tai cấp 3", 1);
    }
    if board != 0 {
        add("Mảnh Khỉ", [60, 40, 20, 10, 0, 0][tier]);
        add("Con Dấu", [10, 6, 4, 2, 0, 0][tier]);
    }
    if top_bonus(board, rank, score) {
        add("Món SKH Beerus tự chọn cấp 10–12", 1);
        if board == 1 {
            add("Trứng Xên Vàng", 1);
        }
    }
    rewards
}

fn claim_top(
    c: &GameCatalog,
    p: &mut PlayerSnapshot,
    w: &Winner,
    now: u64,
) -> Result<String, String> {
    if w.player_id != p.id.0 || w.board >= 3 || !(1..=100).contains(&w.rank) || w.score == 0 {
        return Err("Kết quả không hợp lệ.".into());
    }
    let flag = 1u8 << w.board;
    if p.item_time.noel.claimed & flag != 0 {
        return Err("Bạn đã nhận quà bảng này.".into());
    }
    let t = tier(w.rank);
    let count = if w.board == 1 {
        [5, 3, 2, 1, 0, 0][t]
    } else {
        [3, 2, 1, 0, 0, 0][t]
    };
    let tickets = if w.board == 1 {
        [0, 0, 0, 0, 50, 20][t]
    } else {
        [0, 0, 0, 50, 20, 10][t]
    };
    for (id, q) in [
        (1283, [140, 120, 100, 40, 20, 10][t]),
        (1559, count),
        (1634, count),
        (1690, tickets),
    ] {
        if q > 0 {
            give(c, p, id, q, vec![], now)?;
        }
    }
    if w.board == 1 {
        let days = [0, 0, 0, 365, 180, 60][t];
        give(
            c,
            p,
            746,
            1,
            if days > 0 { time_limit(days) } else { vec![] },
            now,
        )?;
    }
    if w.board != 0 && w.rank <= 3 {
        give(
            c,
            p,
            ARMOR,
            1,
            vec![ItemOption {
                option_id: 9,
                param: 0,
            }],
            now,
        )?;
    }
    if top_bonus(w.board, w.rank, w.score) {
        p.item_time.noel.destruction = p.item_time.noel.destruction.saturating_add(1);
    }
    p.item_time.noel.claimed |= flag;
    let mut msg = format!("Đã nhận quà Top {} bảng {}.", w.rank, BOARDS[w.board]);
    if !w.pending.is_empty() {
        msg.push_str(" Quà đang chờ bổ sung được lưu riêng: ");
        msg.push_str(
            &w.pending
                .iter()
                .map(|(name, count)| format!("{name} ×{count}"))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if top_bonus(w.board, w.rank, w.score) {
        msg.push_str(". Chọn thêm 1 món Hủy Diệt tại Bà Hạt Mít.");
    }
    Ok(msg)
}
// Collection credit comes from successful box openings, never from moving a
// single costume between accounts. Costume template order is stable (1833..1839).
fn costume_name(index: usize) -> &'static str {
    COSTUME_NAMES[index].split_whitespace().last().unwrap_or(COSTUME_NAMES[index])
}

const REROLL_DUP_COST: u16 = 2;
const UPGRADE_DUP_COST: u16 = 3;
const MAX_COSTUME_UPGRADE_LEVEL: i32 = 5;

fn passive_summary(n: &nro_domain::NoelProgress) -> String {
    match n.collection_count() {
        7 => "Nội tại vĩnh viễn: +10% HP/KI/SĐ, +5% STCM & Vòng Băng Tuyết.".into(),
        5..=6 => "Nội tại vĩnh viễn: +6% HP/KI/SĐ (đạt 7/7 lên +10% & +5% STCM).".into(),
        3..=4 => "Nội tại vĩnh viễn: +3% HP/KI/SĐ (đạt 5/7 lên +6%, 7/7 lên +10%).".into(),
        _ => "Nội tại: chưa mở (3/7: +3%, 5/7: +6%, 7/7: +10% HP/KI/SĐ & +5% STCM).".into(),
    }
}

fn equipped_permanent_tru_cot_idx(p: &PlayerSnapshot) -> Option<usize> {
    p.equipment.iter().position(|item| {
        item.slot == 5
            && (FIRST_COSTUME..=LAST_COSTUME).contains(&item.template_id.0)
            && !item.options.iter().any(|o| o.option_id == 93)
    })
}

fn collection_menu(n: &nro_domain::NoelProgress) -> (String, Vec<&'static str>) {
    let count = n.collection_count();
    let passive = passive_summary(n);
    if !n.collection_complete() {
        let missing = (0..COSTUME_NAMES.len())
            .filter(|&i| n.costume_mask & (1 << i) == 0)
            .map(costume_name)
            .collect::<Vec<_>>()
            .join(", ");
        return (
            format!(
                "Bộ sưu tập Trụ Cột • {count}/7\nCòn thiếu {missing}.\n{passive}\nTinh Hoa Trụ Cột: {} (mở trùng +1).\nĐủ 7 bộ mở Vòng Băng Tuyết và chọn 1 Trụ Cột VIP vĩnh viễn (35–40% SĐ/HP/KI + 5 dòng cao cấp).",
                n.dup_points
            ),
            vec!["Quay lại", "Nâng cấp &\nTẩy dòng"],
        );
    }
    if let Some(name) = n
        .chosen_costume
        .checked_sub(1)
        .and_then(|i| COSTUME_NAMES.get(i as usize))
    {
        return (
            format!(
                "Bộ sưu tập Trụ Cột • 7/7\n{passive}\nĐã nhận {name} VIP vĩnh viễn.\nTinh Hoa Trụ Cột: {} (mở trùng +1).",
                n.dup_points
            ),
            vec!["Quay lại", "Nâng cấp &\nTẩy dòng"],
        );
    }
    let mut choices = (0..COSTUME_NAMES.len()).map(costume_name).collect::<Vec<_>>();
    choices.push("Quay lại");
    (
        format!(
            "Bộ sưu tập Trụ Cột • 7/7\n{passive}\nTinh Hoa Trụ Cột: {}. Chọn 1 Trụ Cột VIP vĩnh viễn (35–40% SĐ/HP/KI + 5 dòng cao cấp). Bạn được xem lại trước khi xác nhận.",
            n.dup_points
        ),
        choices,
    )
}

fn workshop_menu(c: &GameCatalog, p: &PlayerSnapshot) -> (String, Vec<&'static str>) {
    let dup = p.item_time.noel.dup_points;
    let status = if let Some(idx) = equipped_permanent_tru_cot_idx(p) {
        let item = &p.equipment[idx];
        let name = c
            .items
            .get(&item.template_id)
            .map_or("Trụ Cột", |t| t.name.as_str());
        let level = item
            .options
            .iter()
            .find(|o| o.option_id == 72)
            .map_or(0, |o| o.param);
        let sd = item.options.iter().find(|o| o.option_id == 50).map_or(0, |o| o.param);
        let hp = item.options.iter().find(|o| o.option_id == 77).map_or(0, |o| o.param);
        let ki = item.options.iter().find(|o| o.option_id == 103).map_or(0, |o| o.param);
        format!(
            "Đang mặc: {name} (Cấp {level}/{MAX_COSTUME_UPGRADE_LEVEL})\nChỉ số chính: +{sd}% SĐ • +{hp}% HP • +{ki}% KI."
        )
    } else {
        "Hãy mặc 1 cải trang Trụ Cột VĨNH VIỄN (không hạn sử dụng) để tẩy dòng hoặc nâng cấp."
            .into()
    };
    (
        format!(
            "Xưởng Trụ Cột • Tinh Hoa hiện có: {dup}\n{status}\n• Tẩy 5 dòng VIP ({REROLL_DUP_COST} Tinh Hoa): giữ nguyên SĐ/HP/KI & cấp, quay lại 5 dòng cao cấp.\n• Nâng cấp +1% SĐ/HP/KI ({UPGRADE_DUP_COST} Tinh Hoa): tối đa Cấp {MAX_COSTUME_UPGRADE_LEVEL} (+5%)."
        ),
        vec![
            "Tẩy 5 dòng VIP\n(2 Tinh Hoa)",
            "Nâng cấp +1%\n(3 Tinh Hoa)",
            "Thức tỉnh &\nĐá tẩy CT",
            "Quay lại",
        ],
    )
}

fn reroll_equipped_costume(
    c: &GameCatalog,
    p: &mut PlayerSnapshot,
    seed: u64,
) -> Result<String, String> {
    let idx = equipped_permanent_tru_cot_idx(p)
        .ok_or("Hãy mặc 1 cải trang Trụ Cột vĩnh viễn để tẩy dòng.")?;
    if p.item_time.noel.dup_points < REROLL_DUP_COST {
        return Err(format!(
            "Cần {REROLL_DUP_COST} Tinh Hoa Trụ Cột (hiện có {}). Mở trùng Trụ Cột sẽ tự cộng +1.",
            p.item_time.noel.dup_points
        ));
    }
    let mut rng = crate::boss_rewards::RewardRng::from_seed(seed);
    let new_bonus = crate::custom_world_bosses::roll_vip_costume_bonus_options(&mut rng);
    let item = &mut p.equipment[idx];
    item.options.retain(|o| {
        !crate::custom_world_bosses::SPECIAL_COSTUME_BONUS_OPTION_IDS.contains(&o.option_id)
    });
    item.options.extend(new_bonus);
    let name = c
        .items
        .get(&item.template_id)
        .map_or("Trụ Cột", |t| t.name.as_str());
    p.item_time.noel.dup_points -= REROLL_DUP_COST;
    Ok(format!(
        "Đã tẩy lại 5 dòng VIP cho {name}! Còn {} Tinh Hoa Trụ Cột.",
        p.item_time.noel.dup_points
    ))
}

fn upgrade_equipped_costume(c: &GameCatalog, p: &mut PlayerSnapshot) -> Result<String, String> {
    let idx = equipped_permanent_tru_cot_idx(p)
        .ok_or("Hãy mặc 1 cải trang Trụ Cột vĩnh viễn để nâng cấp.")?;
    let current_level = p.equipment[idx]
        .options
        .iter()
        .find(|o| o.option_id == 72)
        .map_or(0, |o| o.param);
    if current_level >= MAX_COSTUME_UPGRADE_LEVEL {
        return Err(format!(
            "Cải trang Trụ Cột đã đạt cấp nâng cấp tối đa (Cấp {MAX_COSTUME_UPGRADE_LEVEL})."
        ));
    }
    if p.item_time.noel.dup_points < UPGRADE_DUP_COST {
        return Err(format!(
            "Cần {UPGRADE_DUP_COST} Tinh Hoa Trụ Cột (hiện có {}). Mở trùng Trụ Cột sẽ tự cộng +1.",
            p.item_time.noel.dup_points
        ));
    }
    let next_level = current_level + 1;
    let item = &mut p.equipment[idx];
    for stat_id in [50_i16, 77_i16, 103_i16] {
        if let Some(opt) = item.options.iter_mut().find(|o| o.option_id == stat_id) {
            opt.param = opt.param.saturating_add(1);
        } else {
            item.options.push(ItemOption {
                option_id: stat_id,
                param: 1,
            });
        }
    }
    if let Some(lvl_opt) = item.options.iter_mut().find(|o| o.option_id == 72) {
        lvl_opt.param = next_level;
    } else {
        item.options.push(ItemOption {
            option_id: 72,
            param: next_level,
        });
    }
    let name = c
        .items
        .get(&item.template_id)
        .map_or("Trụ Cột", |t| t.name.as_str());
    p.item_time.noel.dup_points -= UPGRADE_DUP_COST;
    Ok(format!(
        "Nâng cấp {name} lên Cấp {next_level}/{MAX_COSTUME_UPGRADE_LEVEL} thành công (+1% SĐ/HP/KI)! Còn {} Tinh Hoa.",
        p.item_time.noel.dup_points
    ))
}

fn claim_costume(
    c: &GameCatalog,
    p: &mut PlayerSnapshot,
    now: u64,
    index: usize,
    seed: u64,
) -> Result<String, String> {
    let n = &p.item_time.noel;
    if !n.collection_complete() {
        return Err("Cần mở đủ 7 Trụ Cột khác nhau.".into());
    }
    if n.chosen_costume != 0 {
        return Err("Bạn đã nhận cải trang vĩnh viễn từ bộ sưu tập.".into());
    }
    let name = COSTUME_NAMES.get(index).ok_or("Lựa chọn không hợp lệ.")?;
    let mut rng = crate::boss_rewards::RewardRng::from_seed(seed);
    let options = crate::custom_world_bosses::roll_vip_noel_costume_options(&mut rng);
    give(c, p, FIRST_COSTUME + index as i16, 1, options, now)?;
    p.item_time.noel.chosen_costume = index as u8 + 1;
    Ok(format!(
        "Đã nhận {name} VIP vĩnh viễn (35–40% SĐ/HP/KI + 5 dòng cao cấp). Nội tại +10% HP/KI/SĐ, +5% STCM & Vòng Băng Tuyết đã kích hoạt!"
    ))
}

fn claim_stars(c: &GameCatalog, p: &mut PlayerSnapshot, now: u64) -> Result<String, String> {
    let n = p.item_time.noel;
    let mut got = Vec::new();
    for (i, level) in [1, 2, 3, 5, 7].into_iter().enumerate() {
        if n.stars < level || n.milestones & (1 << i) != 0 {
            continue;
        }
        match level {
            1 | 2 => {
                p.item_time.noel.blue_boxes = p.item_time.noel.blue_boxes.saturating_add(level)
            }
            3 | 5 => give(c, p, 1634, if level == 3 { 1 } else { 2 }, vec![], now)?,
            7 => give(c, p, 1536, 1, vec![], now)?,
            _ => unreachable!(),
        }
        p.item_time.noel.milestones |= 1 << i;
        got.push(level.to_string());
    }
    if got.is_empty() {
        return Err("Bạn chưa có mốc mới để nhận.".into());
    }
    Ok(format!(
        "Đã ghi nhận các mốc {}. Còn {} Hộp Ngọc Rồng Xanh chờ bổ sung vật phẩm.",
        got.join(", "),
        p.item_time.noel.blue_boxes
    ))
}
impl Noel {
    pub(super) fn ended(&self, now: u64) -> bool {
        let s = self.get();
        s.enabled && now / 1000 >= s.end_sec.saturating_add(60)
    }
}
impl RuntimeHandler {
    // Only seal results on the first actual prize request, never on pause.
    fn noel_winners(&self) -> Result<Vec<Winner>, String> {
        let _guard = self.noel.results.lock().expect("noel standings");
        if !self.noel.ended(unix_time_millis()) {
            return Err("Chưa đến giờ nhận quà.".into());
        }
        let path = self.noel.dir.join("noel-2026-top100.json");
        match std::fs::read(&path) {
            Ok(bytes) => {
                return serde_json::from_slice(&bytes)
                    .map_err(|_| "Không đọc được kết quả đã chốt.".into());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("Không mở được kết quả Noel.".into()),
        }
        let winners = {
            let state = self.live_ops.read();
            let mut all = Vec::new();
            for board in 0..3 {
                let mut list = state
                    .ranking_stats
                    .iter()
                    .filter(|(_, v)| v.noel[board] > 0)
                    .collect::<Vec<_>>();
                list.sort_by_key(|(id, v)| (std::cmp::Reverse(v.noel[board]), **id));
                for (i, (id, v)) in list.into_iter().take(100).enumerate() {
                    let score = v.noel[board];
                    all.push(Winner {
                        player_id: *id,
                        name: v.player_name.clone(),
                        board,
                        rank: i + 1,
                        score,
                        pending: pending_rewards(board, i + 1, score),
                    });
                }
            }
            all
        };
        if winners.is_empty() {
            return Err("Chưa có điểm trên bảng xếp hạng.".into());
        }
        let tmp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(&winners).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&self.noel.dir)
            .and_then(|_| std::fs::write(&tmp, bytes))
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|_| "Không thể lưu kết quả Noel.".to_owned())?;
        Ok(winners)
    }
    pub(super) fn noel_prize_menu(
        &self,
        session: SessionContext,
        p: &PlayerSnapshot,
        page: u8,
    ) -> Vec<Message> {
        let npc = NpcTemplateId(21);
        let n = p.item_time.noel;
        let (prompt, labels) = match page {
            6 => (
                format!(
                    "Noel 2026 • Đã đạt {} / 7 món đã ép đủ 8 sao. Mốc nhận quà 1, 2, 3, 5, 7.\nHộp Ngọc Rồng Xanh chờ bổ sung {}. Món Hủy Diệt được chọn {}.",
                    n.stars, n.blue_boxes, n.destruction
                ),
                vec![
                    "Chức năng\nthường",
                    "Quà 8 sao",
                    "Quà Top",
                    "Chọn Hủy Diệt",
                    "99 phiếu\nđổi Capsule",
                    "Sưu tập\nTrụ Cột",
                ],
            ),
            7 => (
                "Chọn bảng nhận thưởng một lần sau khi chốt điểm.".into(),
                vec!["Hộp Kẹo", "Túi Quà", "Thiệp", "Quay lại"],
            ),
            8 => (
                format!(
                    "Chọn 1 món Hủy Diệt theo hành tinh. Còn {} lượt.",
                    n.destruction
                ),
                vec!["Áo", "Quần", "Găng", "Giày", "Nhẫn"],
            ),
            9 => collection_menu(&n),
            10..=16 if n.collection_complete() && n.chosen_costume == 0 => (
                format!("Nhận {} VIP vĩnh viễn?\n35–40% sức đánh, HP, KI và 5 dòng cao cấp (không ra dòng thấp).\nChỉ được chọn một lần, không mất 7 bộ đã sưu tập.",
                    COSTUME_NAMES[usize::from(page - 10)]),
                vec!["Xác nhận", "Chọn lại"],
            ),
            17 => workshop_menu(&self.catalog(), p),
            _ => return Vec::new(),
        };
        let Ok(msg) = encode_npc_menu(npc, &prompt, labels) else {
            return Vec::new();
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
    fn noel_prize_select(
        &self,
        session: SessionContext,
        p: &PlayerSnapshot,
        page: u8,
        sel: usize,
    ) -> Vec<Message> {
        if (page, sel) == (6, 0) {
            return self.open_npc_menu_inner(session, 21, false);
        }
        let now = unix_time_millis();
        if !(self.noel.active(now) || self.noel.ended(now)) {
            return Self::notice("Noel đang tạm dừng.");
        }
        match (page, sel) {
            (6, 5) | (10..=16, 1) | (17, 3) => self.noel_prize_menu(session, p, 9),
            (17, 2) => self.open_event_costume_awakening_menu(session, p),
            (9, 0..=6) if p.item_time.noel.collection_complete()
                            && p.item_time.noel.chosen_costume == 0 =>
                self.noel_prize_menu(session, p, 10 + sel as u8),
            (9, 1) if !p.item_time.noel.collection_complete()
                            || p.item_time.noel.chosen_costume != 0 =>
                self.noel_prize_menu(session, p, 17),
            (9, 0 | 7) if self.noel.active(now) =>
                self.noel_menu(session, p, NpcTemplateId(21), 0),
            (9, 0 | 7) => self.noel_prize_menu(session, p, 6),
            (10..=16, 0) => self.noel_transaction(session, false, |c, p, now| {
                claim_costume(c, p, now, usize::from(page - 10), self.next_drop_entropy())
            }),
            (17, 0) => self.noel_transaction(session, false, |c, p, _| {
                reroll_equipped_costume(c, p, self.next_drop_entropy())
            }),
            (17, 1) => self.noel_transaction(session, false, |c, p, _| {
                upgrade_equipped_costume(c, p)
            }),
            (6, 1) => self.noel_transaction(session, false, claim_stars),
            (6, 2) if !self.noel.ended(now) => {
                Self::notice("Nhận quà Top sau khi sự kiện kết thúc.")
            }
            (6, 2 | 3) => self.noel_prize_menu(session, p, sel as u8 + 5),
            (6, 4) => self.noel_transaction(session, false, |c, p, now| {
                take(p, 1690, 99)?;
                give(c, p, 1559, 1, vec![], now)?;
                Ok("Đã đổi 99 phiếu lấy 1 Capsule Kích Hoạt.".into())
            }),
            (7, 3) => self.noel_prize_menu(session, p, 6),
            (7, 0..=2) => {
                let winners = match self.noel_winners() {
                    Ok(w) => w,
                    Err(e) => return Self::notice(&e),
                };
                let Some(w) = winners
                    .iter()
                    .find(|w| w.player_id == p.id.0 && w.board == sel)
                else {
                    return Self::notice("Bạn không nằm trong Top 100 của bảng này.");
                };
                self.noel_transaction(session, false, |c, p, now| claim_top(c, p, w, now))
            }
            (8, 0..=4) => self.noel_transaction(session, false, |c, p, now| {
                p.item_time.noel.destruction = p
                    .item_time
                    .noel
                    .destruction
                    .checked_sub(1)
                    .ok_or("Bạn chưa có lượt chọn đồ Hủy Diệt.")?;
                let (id, opts) = nro_services::noel_gear(
                    c,
                    gender_code(p.gender) as u8,
                    true,
                    sel,
                    None,
                    self.next_drop_entropy(),
                )
                .map_err(|e| e.to_string())?;
                give(c, p, id, 1, opts, now)?;
                Ok(format!("Đã nhận {}.", c.items[&ItemTemplateId(id)].name))
            }),
            _ => Vec::new(),
        }
    }

    pub(crate) fn open_event_costume_awakening_menu(
        &self,
        session: SessionContext,
        p: &PlayerSnapshot,
    ) -> Vec<Message> {
        use nro_domain::costume_awakening::{
            AWAKENING_STONE_TEMPLATE_ID, REFORGE_STONE_TEMPLATE_ID, current_special_option,
            is_permanent_event_costume, special_option_spec,
        };
        let c = self.catalog();
        let count_item = |tid: ItemTemplateId| -> i64 {
            p.inventory
                .iter()
                .filter(|item| item.template_id == tid)
                .map(|item| item.quantity)
                .sum()
        };
        let reforge_count = count_item(REFORGE_STONE_TEMPLATE_ID);
        let awaken_count = count_item(AWAKENING_STONE_TEMPLATE_ID);
        let planet_label = match p.gender {
            Gender::Earth => "Trái Đất",
            Gender::Namek => "Namếc",
            Gender::Saiyan => "Xayda (gồm cả nhánh Tank)",
        };
        let costume_info = if let Some(item) = p
            .equipment
            .iter()
            .find(|item| item.slot == 5 && is_permanent_event_costume(item))
        {
            let name = c
                .items
                .get(&item.template_id)
                .map_or("Cải trang sự kiện", |t| t.name.as_str());
            let special_text = current_special_option(item)
                .and_then(|opt| special_option_spec(opt.option_id).map(|s| s.format_value(opt.param)))
                .unwrap_or_else(|| "Chưa thức tỉnh".to_owned());
            format!("Đang mặc: {name}\nDòng ẩn đặc biệt: {special_text}")
        } else {
            "Hãy mặc 1 cải trang sự kiện VĨNH VIỄN (7 Trụ Cột hoặc CT sự kiện vĩnh viễn) để tẩy hoặc thức tỉnh."
                .to_owned()
        };
        let prompt = format!(
            "Thức Tỉnh & Tẩy Cải Trang Sự Kiện\n{costume_info}\nĐá Tẩy Dòng Ẩn: {reforge_count} • Đá Thức Tỉnh: {awaken_count}\nƯu tiên hành tinh: {planet_label} (70% đúng hành tinh, 30% dùng chung).\n• 1 Đá Tẩy Dòng Ẩn: tẩy 5 dòng thường (giữ nguyên SĐ/HP/KI, cấp & dòng ĐB).\n• 1 Đá Thức Tỉnh: khai mở/roll Dòng Ẩn Đặc Biệt (giữ nguyên SĐ/HP/KI & 5 dòng thường)."
        );
        let npc = NpcTemplateId(BA_HAT_MIT_NPC_ID);
        let Ok(msg) = encode_npc_menu(
            npc,
            &prompt,
            [
                "Tẩy 5 dòng ẩn\n(1 Đá Tẩy)",
                "Thức tỉnh /\nRoll dòng ĐB\n(1 Đá Thức Tỉnh)",
                "Quay lại",
            ],
        ) else {
            return Vec::new();
        };
        self.open_npc_menus.lock().expect("npc menus").insert(
            session.id,
            OpenNpcMenu {
                map: p.map_id,
                npc,
                context: OpenNpcMenuContext::BaHatMit(BaHatMitMenu::EventCostumeAwakening),
            },
        );
        vec![msg]
    }

    pub(crate) fn handle_event_costume_awakening_selection(
        &self,
        session: SessionContext,
        p: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        use nro_domain::costume_awakening::{
            AWAKENING_STONE_TEMPLATE_ID, REFORGE_STONE_TEMPLATE_ID, is_permanent_event_costume,
            is_special_awakening_option,
        };
        match selection {
            0 => self.noel_transaction(session, false, |c, next, _| {
                let idx = next
                    .equipment
                    .iter()
                    .position(|item| item.slot == 5 && is_permanent_event_costume(item))
                    .ok_or("Hãy mặc 1 cải trang sự kiện vĩnh viễn để tẩy dòng ẩn.")?;
                take(next, REFORGE_STONE_TEMPLATE_ID.0, 1).map_err(|_| {
                    "Cần 1 Đá Tẩy Dòng Ẩn (mua ở Santa 5 Thỏi Vàng, săn Boss hoặc chợ ký gửi)."
                        .to_owned()
                })?;
                let mut rng = crate::boss_rewards::RewardRng::from_seed(self.next_drop_entropy());
                let new_bonus = crate::custom_world_bosses::roll_vip_costume_bonus_options(&mut rng);
                let item = &mut next.equipment[idx];
                item.options.retain(|o| {
                    !crate::custom_world_bosses::SPECIAL_COSTUME_BONUS_OPTION_IDS
                        .contains(&o.option_id)
                });
                item.options.extend(new_bonus);
                let name = c
                    .items
                    .get(&item.template_id)
                    .map_or("Cải trang sự kiện", |t| t.name.as_str());
                Ok(format!(
                    "Đã dùng 1 Đá Tẩy Dòng Ẩn tẩy lại 5 dòng cao cấp cho {name} (giữ nguyên SĐ/HP/KI và Dòng Ẩn Đặc Biệt)!"
                ))
            }),
            1 => {
                let mut mythic_broadcast: Option<String> = None;
                let replies = self.noel_transaction(session, false, |c, next, _| {
                    let idx = next
                        .equipment
                        .iter()
                        .position(|item| item.slot == 5 && is_permanent_event_costume(item))
                        .ok_or("Hãy mặc 1 cải trang sự kiện vĩnh viễn để thức tỉnh dòng ẩn đặc biệt.")?;
                    take(next, AWAKENING_STONE_TEMPLATE_ID.0, 1).map_err(|_| {
                        "Cần 1 Đá Thức Tỉnh (mua ở Santa 10 Thỏi Vàng, săn Boss hoặc chợ ký gửi)."
                            .to_owned()
                    })?;
                    let mut rng =
                        crate::boss_rewards::RewardRng::from_seed(self.next_drop_entropy());
                    let (special_opt, spec, is_mythic) =
                        crate::custom_world_bosses::roll_special_awakening_option(
                            next.gender,
                            &mut rng,
                        );
                    let special_param = special_opt.param;
                    let item = &mut next.equipment[idx];
                    item.options
                        .retain(|o| !is_special_awakening_option(o.option_id));
                    item.options.push(special_opt);
                    let name = c
                        .items
                        .get(&item.template_id)
                        .map_or("Cải trang sự kiện", |t| t.name.as_str());
                    let line_text = spec.format_value(special_param);
                    if is_mythic {
                        mythic_broadcast = Some(format!(
                            "Chúc mừng {} vừa thức tỉnh dòng ẩn cực phẩm trên {}: {}!",
                            next.name, name, line_text
                        ));
                    }
                    let tier_tag = if is_mythic { " (CỰC PHẨM!)" } else { "" };
                    Ok(format!(
                        "Thức tỉnh {name} thành công{tier_tag}: {line_text}"
                    ))
                });
                if let Some(announcement) = mythic_broadcast {
                    self.broadcast_global_notice(&announcement, None);
                }
                replies
            }
            2 => self.handle_open_ba_hat_mit_menu(session, p),
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
#[test]
fn noel_top_thresholds_and_retained_items() {
    for (board, points) in [(1, 21000), (2, 41250)] {
        assert!(top_bonus(board, 1, points));
        assert!(!top_bonus(board, 1, points - 1));
        assert!(!top_bonus(board, 2, points));
        let due = pending_rewards(board, 1, points);
        assert!(due.iter().any(|(label, _)| label.contains("Beerus")));
        assert_eq!(
            due.iter().any(|(label, _)| label.contains("Trứng Xên")),
            board == 1
        );
    }
}
