use super::{
    OpenNpcMenu, OpenNpcMenuContext, RuntimeHandler, SessionContext, SessionState,
    black_ball_clock, consume_inventory_template, insert_inventory_reward,
    inventory_template_quantity, unix_time_millis,
};
use nro_domain::{
    ItemOption, ItemTemplateId, MapId, NpcTemplateId, PlayerId, PlayerSnapshot, Position, ZoneId,
};
use nro_persistence::PlayerRepository;
use nro_protocol::Message;
use nro_services::{
    TopEntry, advance_arena_task, encode_currency, encode_item_bag_update, encode_item_time,
    encode_npc_menu, encode_top_list, equipped_player_parts,
};
use nro_world::{WorldCommand, WorldEvent, ZoneKey};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};

const HALL: MapId = MapId(52);
const ARENA: MapId = MapId(113);
const ARENA_23: MapId = MapId(129);
const UNIVERSE_ARENA: MapId = MapId(130);
const GHI_DANH: NpcTemplateId = NpcTemplateId(23);
const TRONG_TAI: NpcTemplateId = NpcTemplateId(22);
const MATCH_MS: u64 = 180_000;
const ROUND_PAUSE_MS: u64 = 20_000;
const GOLD_BAR: ItemTemplateId = ItemTemplateId(457);
const OPPONENTS: [i32; 11] = [-77, -78, -79, -80, -81, -82, -83, -84, -85, -86, -87];
const ARENA_BOSS_FIRST: i32 = -1_700_000_000;
const ARENA_BOSS_LAST: i32 = -1_600_000_000;

pub(super) fn is_arena_boss(id: i32) -> bool {
    (ARENA_BOSS_FIRST..ARENA_BOSS_LAST).contains(&id)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MartialMenu {
    Hall,
    SkipRoundTwo,
    Challenge23,
    ClaimChest,
    Super,
    Universe,
    ChooseRival {
        page: u16,
        paid: bool,
        rivals: [Option<PlayerId>; 5],
    },
}

#[derive(Clone, Copy, Debug)]
struct Fighter {
    id: PlayerId,
    session: SessionContext,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Division {
    kind: u8,
    starts_at: u64,
}

impl Division {
    fn at(now_ms: u64) -> Option<Self> {
        let clock = black_ball_clock(now_ms);
        let hour = clock.second_of_day / 3_600;
        let elapsed = clock.second_of_day % 3_600;
        if elapsed >= 1_800 {
            return None;
        }
        let kind = match hour {
            8 | 13 | 18 => 1,
            9 | 14 | 19 => 2,
            10 | 15 | 20 => 3,
            11 | 16 | 21 => 4,
            12 | 17 | 22 | 23 => 5,
            _ => return None,
        };
        Some(Self {
            kind,
            starts_at: now_ms / 1_000 * 1_000 + (1_800 - elapsed) * 1_000,
        })
    }

    fn name(self) -> &'static str {
        [
            "Nhi đồng",
            "Siêu cấp 1",
            "Siêu cấp 2",
            "Siêu cấp 3",
            "Ngoại hạng",
        ][usize::from(self.kind - 1)]
    }

    fn fee(self) -> i64 {
        if self.kind == 5 {
            10_000
        } else {
            i64::from(self.kind) * 2
        }
    }

    fn eligible(self, player: &PlayerSnapshot) -> bool {
        if self.kind == 5 {
            return player.gems >= self.fee();
        }
        let required = 1_500_000_i64 * i64::from(self.kind).pow(10);
        player.power >= required && player.potential >= required && player.gold >= self.fee()
    }
}

#[derive(Debug)]
struct Registration {
    division: Division,
    entrants: Vec<Fighter>,
}

#[derive(Debug)]
struct Bracket {
    division: Division,
    round: u8,
    pending: VecDeque<Fighter>,
    winners: Vec<Fighter>,
    matches: Vec<Duel>,
    next_round_at: u64,
}

#[derive(Debug)]
struct Duel {
    fighters: [Fighter; 2],
    zone: ZoneId,
    start_at: u64,
    deadline: u64,
    started: bool,
}

#[derive(Debug)]
struct SoloBout {
    fighter: Fighter,
    zone: ZoneKey,
    kind: SoloKind,
    boss: Option<i32>,
    start_at: u64,
    deadline: u64,
}

#[derive(Debug)]
enum SoloKind {
    Congress {
        round: u8,
        day: u64,
        pay_with_ruby: Option<bool>,
    },
    Super {
        rival: Box<PlayerSnapshot>,
        paid: bool,
        day: u64,
    },
}

#[derive(Debug)]
pub(super) struct MartialArts {
    registration: Option<Registration>,
    bracket: Option<Bracket>,
    solo: HashMap<PlayerId, SoloBout>,
    next_tick: u64,
    next_boss: i32,
}

impl Default for MartialArts {
    fn default() -> Self {
        Self {
            registration: None,
            bracket: None,
            solo: HashMap::new(),
            next_tick: 0,
            next_boss: ARENA_BOSS_FIRST,
        }
    }
}

impl RuntimeHandler {
    fn martial_arts(&self) -> Arc<Mutex<MartialArts>> {
        Arc::clone(
            &self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .martial_arts,
        )
    }

    pub(super) fn open_martial_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
    ) -> Option<Vec<Message>> {
        let now = unix_time_millis();
        let lobby = ZoneId(0);
        Some(match (player.map_id, npc) {
            (HALL, GHI_DANH) => {
                let state = self.martial_arts();
                let state = state.lock().expect("martial arts state poisoned");
                let title = Division::at(now).map_or_else(
                    || "Ghi danh Đại hội Võ thuật".to_owned(),
                    |division| {
                        format!(
                            "Giải {} đang ghi danh. Đã đăng ký: {}",
                            division.name(),
                            state
                                .registration
                                .as_ref()
                                .filter(|r| r.division == division)
                                .map_or(0, |r| r.entrants.len())
                        )
                    },
                );
                let mut options = vec!["Lịch thi đấu", "Đăng ký", "Đại hội\nlần 23", "Siêu Hạng"];
                if (player.main_task.id, player.main_task.index) == (18, 1) {
                    options.push("Bỏ qua\nNhiệm vụ");
                } else {
                    options.push("Đại hội\nVũ Trụ");
                }
                self.martial_menu(
                    session,
                    player.map_id,
                    npc,
                    MartialMenu::Hall,
                    &title,
                    options,
                )
            }
            (ARENA_23, GHI_DANH) if player.zone_id == lobby => {
                let progress = player
                    .item_time
                    .martial_arts
                    .for_day(black_ball_clock(now).day);
                let fee = progress.round + 1;
                self.martial_menu(
                    session,
                    player.map_id,
                    npc,
                    MartialMenu::Challenge23,
                    &format!(
                        "Đại hội lần 23 · Đã thắng {}/{}",
                        progress.round,
                        OPPONENTS.len()
                    ),
                    vec![
                        "Hướng dẫn".to_owned(),
                        format!("Thi đấu\n{fee} thỏi vàng"),
                        format!("Thi đấu\n{fee} hồng ngọc"),
                        "Nhận Rương Gỗ".to_owned(),
                        "Về\nĐại hội".to_owned(),
                    ],
                )
            }
            (ARENA, TRONG_TAI) if player.zone_id == lobby => {
                let losses = player
                    .item_time
                    .martial_arts
                    .for_day(black_ball_clock(now).day)
                    .super_losses_today;
                self.martial_menu(
                    session,
                    player.map_id,
                    npc,
                    MartialMenu::Super,
                    &format!(
                        "Đại hội Siêu Hạng · Còn {} vé miễn phí",
                        3_u8.saturating_sub(losses)
                    ),
                    [
                        "Top 100",
                        "Hướng dẫn",
                        "Thi đấu",
                        "Đấu bằng\n1 ngọc",
                        "Về\nĐại hội",
                    ],
                )
            }
            (ARENA_23, GHI_DANH) | (ARENA, TRONG_TAI) => Self::notice("Bạn đang ở khu thi đấu"),
            (UNIVERSE_ARENA, TRONG_TAI) => self.martial_menu(
                session,
                UNIVERSE_ARENA,
                TRONG_TAI,
                MartialMenu::Universe,
                "Đại hội võ thuật Vũ Trụ",
                ["Về\nĐại hội"],
            ),
            _ => return None,
        })
    }

    fn martial_menu<S: AsRef<str>>(
        &self,
        session: SessionContext,
        map: MapId,
        npc: NpcTemplateId,
        context: MartialMenu,
        title: &str,
        labels: impl IntoIterator<Item = S>,
    ) -> Vec<Message> {
        let labels: Vec<_> = labels.into_iter().collect();
        match encode_npc_menu(npc, title, labels.iter().map(AsRef::as_ref)) {
            Ok(message) => {
                self.open_npc_menus
                    .lock()
                    .expect("NPC menu registry poisoned")
                    .insert(
                        session.id,
                        OpenNpcMenu {
                            map,
                            npc,
                            context: OpenNpcMenuContext::MartialArts(context),
                        },
                    );
                vec![message]
            }
            Err(error) => Self::protocol_failure(session, "martial_arts_menu", &error),
        }
    }

    pub(super) fn confirm_martial_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: MartialMenu,
        selection: usize,
    ) -> Vec<Message> {
        match (menu, selection) {
            (MartialMenu::Hall, 0) => Self::notice(
                "Giờ Việt Nam: Nhi đồng 8h, 13h, 18h; Siêu cấp 1 lúc 9h, 14h, 19h; Siêu cấp 2 lúc 10h, 15h, 20h; Siêu cấp 3 lúc 11h, 16h, 21h; Ngoại hạng 12h, 17h, 22h, 23h. Ghi danh 30 phút đầu mỗi khung giờ.",
            ),
            (MartialMenu::Hall, 1) => {
                self.register_for_tournament(session, player, unix_time_millis())
            }
            (MartialMenu::Hall, 2) => self.move_to_martial_lobby(session, player, ARENA_23),
            (MartialMenu::Hall, 3) => self.move_to_martial_lobby(session, player, ARENA),
            (MartialMenu::Hall, 4) if (player.main_task.id, player.main_task.index) == (18, 1) => {
                self.martial_menu(
                    session,
                    HALL,
                    GHI_DANH,
                    MartialMenu::SkipRoundTwo,
                    "Bỏ qua bước thắng vòng 2? Bạn vẫn cần báo cáo để kết thúc nhiệm vụ.",
                    ["Đồng ý", "Từ chối"],
                )
            }
            (MartialMenu::Hall, 4) => self.move_to_martial_lobby(session, player, UNIVERSE_ARENA),
            (MartialMenu::SkipRoundTwo, 0) => self.finish_arena_task(session),
            (MartialMenu::Challenge23, 0) => Self::notice(
                "Đấu lần lượt 11 đối thủ. Mỗi lần thắng nâng một cấp Rương Gỗ. Mỗi ngày nhận một rương.",
            ),
            (MartialMenu::Challenge23, 1 | 2) => {
                self.start_congress_bout(session, player, selection == 2)
            }
            (MartialMenu::Challenge23, 3) => self.martial_menu(
                session,
                ARENA_23,
                GHI_DANH,
                MartialMenu::ClaimChest,
                "Mỗi ngày chỉ nhận được một Rương Gỗ. Nhận rương ở cấp hiện tại?",
                ["Nhận rương", "Từ chối"],
            ),
            (MartialMenu::ClaimChest, 0) => self.claim_congress_chest(session),
            (MartialMenu::Challenge23 | MartialMenu::Super, 4) => {
                self.handle_npc_map_change(session, player, HALL)
            }
            (MartialMenu::Universe, 0) => self.handle_npc_map_change(session, player, HALL),
            (MartialMenu::Super, 0) => self.martial_top(session, player),
            (MartialMenu::Super, 1) => Self::notice(
                "Thách đấu bản sao của người xếp trên bạn. Thắng sẽ đổi hạng; thua mất một vé miễn phí. Mỗi ngày có 3 vé. Hết vé có thể đấu bằng 1 ngọc xanh.",
            ),
            (MartialMenu::Super, 2 | 3) => self.open_rival_menu(session, player, 0, selection == 3),
            (MartialMenu::ChooseRival { paid, rivals, .. }, 0..=4) => match rivals[selection] {
                Some(rival) => self.start_super_bout(session, player, rival, paid),
                None => Self::notice("Đối thủ đã thay đổi, hãy mở lại danh sách."),
            },
            (MartialMenu::ChooseRival { page, paid, .. }, 5) => {
                self.open_rival_menu(session, player, page.saturating_add(1), paid)
            }
            _ => Vec::new(),
        }
    }

    fn move_to_martial_lobby(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        map: MapId,
    ) -> Vec<Message> {
        self.handle_clan_instance_map_change(
            session,
            player,
            map,
            ZoneId(0),
            Position { x: 384, y: 360 },
        )
        .1
    }

    pub(super) fn register_for_tournament(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        now: u64,
    ) -> Vec<Message> {
        let Some(division) = Division::at(now) else {
            return Self::notice("Đã đóng ghi danh. Hãy xem lịch thi đấu.");
        };
        if !division.eligible(player) {
            return Self::notice("Chưa đủ sức mạnh, tiềm năng hoặc phí ghi danh của giải.");
        }
        let state = self.martial_arts();
        let mut state = state.lock().expect("martial arts state poisoned");
        let registration = state.registration.get_or_insert_with(|| Registration {
            division,
            entrants: Vec::new(),
        });
        if registration.division != division
            || registration
                .entrants
                .iter()
                .any(|entry| entry.id == player.id)
        {
            return Self::notice("Đã có tên trong danh sách hoặc giải đang khóa ghi danh.");
        }
        registration.entrants.push(Fighter {
            id: player.id,
            session,
        });
        let unit = if division.kind == 5 {
            "ngọc xanh"
        } else {
            "vàng"
        };
        Self::notice(&format!(
            "Đã ghi danh giải {}. Có mặt tại sảnh lúc phút 30. Phí {} {unit} được trừ khi vào trận đầu.",
            division.name(),
            division.fee()
        ))
    }

    fn finish_arena_task(&self, session: SessionContext) -> Vec<Message> {
        let catalog = self.catalog();
        let result = self.martial_player_mut(session, |active| {
            if (active.main_task.id, active.main_task.index) != (18, 1) {
                return Err("Bạn không có nhiệm vụ thắng vòng 2.".to_owned());
            }
            advance_arena_task(&catalog, active, unix_time_millis()).map_err(|err| err.to_string())
        });
        match result {
            Ok((player, update)) => {
                self.task_progress_messages(session, &player, update, "martial_arts_task")
            }
            Err(err) => Self::notice(&err),
        }
    }

    fn martial_player_mut<T>(
        &self,
        session: SessionContext,
        update: impl FnOnce(&mut PlayerSnapshot) -> Result<T, String>,
    ) -> Result<(PlayerSnapshot, T), String> {
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            return Err("Phiên người chơi đã hết hiệu lực.".to_owned());
        };
        let mut candidate = active.as_ref().clone();
        let result = update(&mut candidate)?;
        active.replace_dirty(candidate.clone());
        Ok((candidate, result))
    }

    fn claim_congress_chest(&self, session: SessionContext) -> Vec<Message> {
        let catalog = self.catalog();
        let now = unix_time_millis();
        match self.martial_player_mut(session, |player| {
            let mut progress = player
                .item_time
                .martial_arts
                .for_day(black_ball_clock(now).day);
            if progress.round == 0 || progress.chest_claimed {
                return Err("Bạn chưa có Rương Gỗ để nhận hôm nay.".to_owned());
            }
            insert_inventory_reward(
                &catalog,
                player,
                ItemTemplateId(570),
                1,
                vec![
                    ItemOption {
                        option_id: 72,
                        param: i32::from(progress.round),
                    },
                    ItemOption {
                        option_id: 30,
                        param: 0,
                    },
                ],
                now,
            )
            .map_err(|err| err.to_string())?;
            progress.chest_claimed = true;
            player.item_time.martial_arts = progress;
            Ok(progress.round)
        }) {
            Ok((player, level)) => {
                let mut messages = Self::notice(&format!("Đã nhận Rương Gỗ cấp {level}."));
                if let Ok(bag) = encode_item_bag_update(&catalog, &player) {
                    messages.push(bag);
                }
                messages
            }
            Err(err) => Self::notice(&err),
        }
    }

    fn start_congress_bout(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        use_ruby: bool,
    ) -> Vec<Message> {
        let now = unix_time_millis();
        let day = black_ball_clock(now).day;
        let progress = player.item_time.martial_arts.for_day(day);
        if progress.chest_claimed || usize::from(progress.round) >= OPPONENTS.len() {
            return Self::notice("Bạn đã hoàn thành lượt Đại hội hôm nay.");
        }
        let fee = i64::from(progress.round) + 1;
        if use_ruby && player.ruby < fee {
            return Self::notice("Không đủ hồng ngọc.");
        }
        if !use_ruby && inventory_template_quantity(player, GOLD_BAR) < fee {
            return Self::notice("Không đủ thỏi vàng.");
        }
        let state = self.martial_arts();
        let mut state = state.lock().expect("martial arts state poisoned");
        self.reserve_solo_bout(
            &mut state,
            session,
            player,
            ARENA_23,
            SoloKind::Congress {
                round: progress.round,
                day,
                pay_with_ruby: Some(use_ruby),
            },
            now,
        )
        .unwrap_or_else(|err| Self::notice(&err))
    }

    fn ensure_martial_rank(&self, id: PlayerId) -> Result<(), String> {
        if self.live_ops.read().martial_ranks.contains_key(&id.0) {
            return Ok(());
        }
        self.live_ops.mutate(|state| {
            let next = state
                .martial_ranks
                .values()
                .map(|entry| entry.0)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            state.martial_ranks.entry(id.0).or_insert((next, 0, 0));
            Ok(())
        })
    }

    fn ranked_players(&self) -> Vec<(PlayerId, u64, u32, u32)> {
        let mut ranked: Vec<_> = self
            .live_ops
            .read()
            .martial_ranks
            .iter()
            .map(|(&id, &(rank, wins, losses))| (PlayerId(id), rank, wins, losses))
            .collect();
        ranked.sort_unstable_by_key(|entry| (entry.1, entry.0.0));
        ranked
    }

    fn martial_profile(&self, id: PlayerId) -> Option<PlayerSnapshot> {
        let session = self
            .sessions
            .lock()
            .expect("session state poisoned")
            .session_for_player(id);
        session
            .and_then(|sid| self.active_player(sid))
            .map(|player| *player)
            .or_else(|| self.repository.as_ref()?.load_by_id(id).ok().flatten())
    }

    fn martial_top(&self, session: SessionContext, player: &PlayerSnapshot) -> Vec<Message> {
        if let Err(err) = self.ensure_martial_rank(player.id) {
            return Self::notice(&err);
        }
        let catalog = self.catalog();
        let entries: Vec<_> = self
            .ranked_players()
            .into_iter()
            .take(100)
            .filter_map(|(id, rank, wins, losses)| {
                let rival = self.martial_profile(id)?;
                let (body, leg) = equipped_player_parts(&catalog, &rival);
                Some(TopEntry {
                    rank: i32::try_from(rank).ok()?,
                    player_id: i32::try_from(id.0).ok()?,
                    head: rival.head,
                    body,
                    leg,
                    name: rival.name,
                    info1: format!("Thắng: {wins}"),
                    info2: format!("Thua: {losses}"),
                })
            })
            .collect();
        match encode_top_list(
            "Top 100 Siêu Hạng",
            &entries,
            self.client_version(session.id),
        ) {
            Ok(message) => vec![message],
            Err(err) => Self::protocol_failure(session, "martial_arts_top", &err),
        }
    }

    fn martial_rivals(&self, id: PlayerId) -> Vec<(PlayerId, u64)> {
        let rank = self
            .live_ops
            .read()
            .martial_ranks
            .get(&id.0)
            .map_or(u64::MAX, |entry| entry.0);
        self.ranked_players()
            .into_iter()
            .rev()
            .filter(|entry| entry.1 < rank && (entry.1 > 10 || rank <= 100))
            .map(|entry| (entry.0, entry.1))
            .collect()
    }

    fn open_rival_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        page: u16,
        paid: bool,
    ) -> Vec<Message> {
        if let Err(err) = self.ensure_martial_rank(player.id) {
            return Self::notice(&err);
        }
        let rivals = self.martial_rivals(player.id);
        let offset = usize::from(page) * 5;
        let mut labels: Vec<_> = rivals
            .iter()
            .skip(offset)
            .take(5)
            .map(|&(id, rank)| {
                self.martial_profile(id).map_or_else(
                    || format!("Hạng {rank}"),
                    |p| format!("#{rank}\n{}", p.name),
                )
            })
            .collect();
        if labels.is_empty() {
            return Self::notice("Hiện chưa có đối thủ xếp trên đủ điều kiện thách đấu.");
        }
        if rivals.len() > offset + 5 {
            labels.push("Trang sau".to_owned());
        }
        let displayed =
            std::array::from_fn(|index| rivals.get(offset + index).map(|entry| entry.0));
        self.martial_menu(
            session,
            ARENA,
            TRONG_TAI,
            MartialMenu::ChooseRival {
                page,
                paid,
                rivals: displayed,
            },
            "Chọn đối thủ Siêu Hạng",
            labels,
        )
    }

    fn start_super_bout(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        rival_id: PlayerId,
        paid: bool,
    ) -> Vec<Message> {
        let now = unix_time_millis();
        let losses = player
            .item_time
            .martial_arts
            .for_day(black_ball_clock(now).day)
            .super_losses_today;
        if (!paid && losses >= 3) || (paid && player.gems == 0) {
            return Self::notice("Bạn đã hết vé miễn phí hoặc không đủ ngọc xanh.");
        }
        let rivals = self.martial_rivals(player.id);
        let Some(rival) = rivals
            .iter()
            .find(|entry| entry.0 == rival_id)
            .and_then(|entry| self.martial_profile(entry.0))
        else {
            return Self::notice("Đối thủ hiện không khả dụng, hãy mở lại danh sách.");
        };
        let state = self.martial_arts();
        let mut state = state.lock().expect("martial arts state poisoned");
        match self.reserve_solo_bout(
            &mut state,
            session,
            player,
            ARENA,
            SoloKind::Super {
                rival: Box::new(rival),
                paid,
                day: black_ball_clock(now).day,
            },
            now,
        ) {
            Ok(messages) => messages,
            Err(err) => Self::notice(&err),
        }
    }

    fn reserve_solo_bout(
        &self,
        state: &mut MartialArts,
        session: SessionContext,
        player: &PlayerSnapshot,
        map: MapId,
        kind: SoloKind,
        now: u64,
    ) -> Result<Vec<Message>, String> {
        if player.hp <= 0 || state.solo.contains_key(&player.id) {
            return Err("Bạn chưa thể bắt đầu trận mới.".to_owned());
        }
        let zone_id = self
            .empty_arena_zone(map)
            .ok_or("Võ đài đang đầy, hãy quay lại sau.")?;
        let (moved, mut messages) = self.handle_clan_instance_map_change(
            session,
            player,
            map,
            zone_id,
            Position { x: 334, y: 264 },
        );
        if !moved {
            return Err("Không thể vào võ đài.".to_owned());
        }
        state.solo.insert(
            player.id,
            SoloBout {
                fighter: Fighter {
                    id: player.id,
                    session,
                },
                zone: ZoneKey {
                    map_id: map,
                    zone_id,
                },
                kind,
                boss: None,
                start_at: now + 10_000,
                deadline: now + MATCH_MS,
            },
        );
        messages.push(encode_item_time(101, MATCH_MS));
        messages.extend(Self::notice("Chuẩn bị, đối thủ sẽ xuất hiện sau 10 giây."));
        Ok(messages)
    }

    fn empty_arena_zone(&self, map: MapId) -> Option<ZoneId> {
        let count = self.catalog().maps.get(&map)?.zones;
        let population = self
            .sessions
            .lock()
            .expect("session state poisoned")
            .zone_populations(map);
        (1..count)
            .map(ZoneId)
            .find(|id| population.get(id).copied().unwrap_or(0) == 0)
    }

    fn arena_fighter(&self, fighter: Fighter, zone: ZoneKey) -> Option<Box<PlayerSnapshot>> {
        self.active_player(fighter.session.id)
            .filter(|p| p.id == fighter.id && p.map_id == zone.map_id && p.zone_id == zone.zone_id)
    }

    fn in_ring(p: &PlayerSnapshot) -> bool {
        p.hp > 0 && (158..611).contains(&p.position.x) && p.position.y <= 288
    }

    fn fighter_notice(&self, fighter: Fighter, messages: Vec<Message>) {
        self.send_session_messages(fighter.session.id, messages, "martial_arts_update");
    }

    fn martial_targeting(&self, fighter: Fighter, opponent: Option<PlayerId>) {
        if let Ok(response) = self.world.execute(WorldCommand::UpdatePlayerTargeting {
            player_id: fighter.id,
            pk_type: if opponent.is_some() { 3 } else { 0 },
            flag: 0,
            kill_target: None,
            pvp_opponents: opponent.into_iter().collect(),
        }) {
            self.dispatch_world_response(&response);
        }
    }

    fn return_from_arena(&self, fighter: Fighter, zone: ZoneKey, destination: MapId, reason: &str) {
        if self
            .active_player(fighter.session.id)
            .is_some_and(|p| p.id == fighter.id)
        {
            let mut messages = Self::notice(reason);
            self.martial_targeting(fighter, None);
            if let Some(mut player) = self.arena_fighter(fighter, zone) {
                if player.hp <= 0
                    && let Ok(response) = self.world.execute(WorldCommand::RevivePlayerIfDead {
                        player_id: fighter.id,
                        full_vitals: true,
                    })
                {
                    self.dispatch_world_response(&response);
                    player = self.arena_fighter(fighter, zone).unwrap_or(player);
                }
                messages.extend(if destination == HALL {
                    self.handle_npc_map_change(fighter.session, &player, HALL)
                } else {
                    self.move_to_martial_lobby(fighter.session, &player, destination)
                });
            }
            messages.push(encode_item_time(101, 0));
            self.fighter_notice(fighter, messages);
        }
    }

    pub(super) fn tick_martial_arts(&self, now: u64) {
        let state = self.martial_arts();
        let mut state = state.lock().expect("martial arts state poisoned");
        if now < state.next_tick {
            return;
        }
        state.next_tick = now.saturating_add(300);
        self.tick_bracket(&mut state, now);
        if state.solo.is_empty() {
            return;
        }
        let mut bouts = std::mem::take(&mut state.solo);
        bouts.retain(|_, bout| self.tick_solo_bout(&mut state.next_boss, bout, now));
        state.solo = bouts;
    }

    fn tick_bracket(&self, state: &mut MartialArts, now: u64) {
        if state.bracket.is_none()
            && state
                .registration
                .as_ref()
                .is_some_and(|r| now >= r.division.starts_at)
        {
            let Some(mut signup) = state.registration.take() else {
                return;
            };
            signup.entrants.retain(|f| {
                self.active_player(f.session.id).is_some_and(|p| {
                    p.id == f.id && p.map_id == HALL && p.hp > 0 && signup.division.eligible(&p)
                })
            });
            if signup.entrants.len() < 2 {
                for fighter in signup.entrants {
                    self.fighter_notice(
                        fighter,
                        Self::notice("Giải đã hủy vì thiếu người tham gia."),
                    );
                }
            } else {
                state.bracket = Some(Bracket {
                    division: signup.division,
                    round: 1,
                    pending: signup.entrants.into(),
                    winners: Vec::new(),
                    matches: Vec::new(),
                    next_round_at: now,
                });
            }
        }
        let Some(bracket) = state.bracket.as_mut() else {
            return;
        };
        let round = bracket.round;
        let mut finished = Vec::new();
        bracket
            .matches
            .retain_mut(|duel| match self.tick_duel(duel, now) {
                None => true,
                Some(winner) => {
                    finished.push((duel.fighters, duel.zone, winner));
                    false
                }
            });
        for (fighters, zone_id, winner) in finished {
            for (index, fighter) in fighters.into_iter().enumerate() {
                if winner == Some(index) {
                    if round == 2 {
                        self.fighter_notice(fighter, self.finish_arena_task(fighter.session));
                    }
                    bracket.winners.push(fighter);
                }
                self.return_from_arena(
                    fighter,
                    ZoneKey {
                        map_id: ARENA,
                        zone_id,
                    },
                    HALL,
                    if winner == Some(index) {
                        "Bạn đã thắng vòng đấu."
                    } else {
                        "Trận đấu đã kết thúc."
                    },
                );
            }
        }
        if now < bracket.next_round_at {
            return;
        }
        while bracket.pending.len() >= 2 {
            let Some(zone) = self.empty_arena_zone(ARENA) else {
                break;
            };
            let first = bracket.pending.pop_front().expect("two entrants");
            let second = bracket.pending.pop_front().expect("two entrants");
            if let Some(duel) = self.start_duel(
                [first, second],
                zone,
                (round == 1).then_some(bracket.division),
                now,
            ) {
                bracket.matches.push(duel);
            }
        }
        if bracket.pending.len() >= 2 || !bracket.matches.is_empty() {
            return;
        }
        if let Some(bye) = bracket.pending.pop_front() {
            bracket.winners.push(bye);
        }
        if bracket.winners.len() <= 1 {
            if let Some(winner) = bracket.winners.pop() {
                self.fighter_notice(
                    winner,
                    Self::notice(&format!("Bạn vô địch giải {}!", bracket.division.name())),
                );
            }
            state.bracket = None;
            return;
        }
        bracket.round += 1;
        bracket.pending = std::mem::take(&mut bracket.winners).into();
        bracket.next_round_at = now + ROUND_PAUSE_MS;
    }

    fn start_duel(
        &self,
        fighters: [Fighter; 2],
        zone: ZoneId,
        fee: Option<Division>,
        now: u64,
    ) -> Option<Duel> {
        let eligible = fighters.map(|fighter| {
            self.active_player(fighter.session.id).filter(|p| {
                p.id == fighter.id
                    && p.map_id == HALL
                    && p.hp > 0
                    && fee.is_none_or(|division| division.eligible(p))
            })
        });
        let [Some(first), Some(second)] = eligible else {
            return None;
        };
        for (index, (fighter, player)) in fighters.into_iter().zip([first, second]).enumerate() {
            let position = Position {
                x: if index == 0 { 334 } else { 497 },
                y: 264,
            };
            let (moved, messages) = self.handle_clan_instance_map_change(
                fighter.session,
                &player,
                ARENA,
                zone,
                position,
            );
            if !moved {
                for moved_fighter in &fighters[..index] {
                    self.return_from_arena(
                        *moved_fighter,
                        ZoneKey {
                            map_id: ARENA,
                            zone_id: zone,
                        },
                        HALL,
                        "Võ đài chưa sẵn sàng.",
                    );
                }
                return None;
            }
            self.fighter_notice(fighter, messages);
        }
        if let Some(division) = fee {
            let paid = {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                if fighters.iter().all(|f| matches!(sessions.get(&f.session.id), Some(SessionState::Active(p)) if p.id == f.id && division.eligible(p))) {
                    fighters.iter().filter_map(|f| {
                        let Some(SessionState::Active(p)) = sessions.get_mut(&f.session.id) else { return None };
                        if division.kind == 5 { p.gems -= division.fee(); } else { p.gold -= division.fee(); }
                        p.mark_dirty();
                        Some((*f, encode_currency(p, self.client_version(f.session.id))))
                    }).collect::<Vec<_>>()
                } else { Vec::new() }
            };
            if paid.len() != 2 {
                for f in fighters {
                    self.return_from_arena(
                        f,
                        ZoneKey {
                            map_id: ARENA,
                            zone_id: zone,
                        },
                        HALL,
                        "Không thể thu phí thi đấu.",
                    );
                }
                return None;
            }
            for (fighter, currency) in paid {
                self.fighter_notice(fighter, vec![currency]);
            }
        }
        for fighter in fighters {
            self.fighter_notice(fighter, Self::notice("Trận đấu bắt đầu sau 20 giây."));
        }
        Some(Duel {
            fighters,
            zone,
            start_at: now + ROUND_PAUSE_MS,
            deadline: now + ROUND_PAUSE_MS + MATCH_MS,
            started: false,
        })
    }

    fn tick_duel(&self, duel: &mut Duel, now: u64) -> Option<Option<usize>> {
        let zone = ZoneKey {
            map_id: ARENA,
            zone_id: duel.zone,
        };
        let players = duel
            .fighters
            .map(|fighter| self.arena_fighter(fighter, zone));
        let in_ring = players
            .each_ref()
            .map(|p| p.as_deref().is_some_and(Self::in_ring));
        match in_ring {
            [true, false] => return Some(Some(0)),
            [false, true] => return Some(Some(1)),
            [false, false] => return Some(None),
            _ => {}
        }
        if !duel.started && now >= duel.start_at {
            for i in 0..2 {
                self.martial_targeting(duel.fighters[i], Some(duel.fighters[1 - i].id));
                self.fighter_notice(duel.fighters[i], vec![encode_item_time(101, MATCH_MS)]);
            }
            duel.started = true;
        }
        if now < duel.deadline {
            return None;
        }
        let health_ratio = players.map(|p| {
            p.map_or(0, |p| {
                i128::from(p.hp) * 10_000 / i128::from(p.max_hp.max(1))
            })
        });
        Some(match health_ratio[0].cmp(&health_ratio[1]) {
            std::cmp::Ordering::Greater => Some(0),
            std::cmp::Ordering::Less => Some(1),
            std::cmp::Ordering::Equal => None,
        })
    }

    fn spawn_martial_opponent(&self, bout: &SoloBout, next_boss: &mut i32) -> Option<i32> {
        let id = *next_boss;
        *next_boss = if id + 1 == ARENA_BOSS_LAST {
            ARENA_BOSS_FIRST
        } else {
            id + 1
        };
        let catalog = self.catalog();
        let mut definition = match &bout.kind {
            SoloKind::Congress { round, .. } => {
                crate::world_bosses::duplicate_legacy_boss_definition(
                    &catalog,
                    *OPPONENTS.get(usize::from(*round))?,
                    id,
                )
                .ok()?
            }
            SoloKind::Super { rival, .. } => {
                let (body, leg) = equipped_player_parts(&catalog, rival);
                let stats = rival.derived_stats();
                let mut definition = super::instance_boss_definition(
                    &catalog,
                    &super::PreparedInstanceBoss {
                        runtime_id: id,
                        canonical_id: -43,
                        map_id: bout.zone.map_id,
                        name: rival.name.clone(),
                        head: rival.head,
                        body,
                        leg,
                        attack: stats.attack,
                        max_hp: stats.max_hp,
                        position: Position { x: 497, y: 264 },
                    },
                );
                let phase = definition.phases.first_mut()?;
                phase.defense = stats.defense;
                phase.max_mp = stats.max_mp;
                definition
            }
        };
        definition.notify_disabled = true;
        definition.zone_01_spawn_disabled = false;
        for phase in &mut definition.phases {
            phase.map_id = bout.zone.map_id;
            phase.candidate_map_ids = vec![bout.zone.map_id];
            phase.respawn_delay_ms = u64::MAX;
            phase.lifetime_ms = None;
        }
        self.world
            .execute(WorldCommand::RegisterBoss { definition })
            .ok()?;
        match self.world.execute(WorldCommand::SpawnBoss {
            boss_id: id, map_id: bout.zone.map_id, preferred_zone: Some(bout.zone.zone_id),
            position: Some(Position { x: 497, y: 264 }),
        }) {
            Ok(response) if response.location == Some(bout.zone) => {
                self.dispatch_world_response(&response);
                Some(id)
            }
            Ok(response) if response.updates.iter().any(|update|
                matches!(update.event, WorldEvent::BossJoined { boss_id, zone, .. } if boss_id == id && zone == bout.zone)
            ) => {
                self.dispatch_world_response(&response);
                Some(id)
            }
            _ => { self.remove_martial_boss(id); None }
        }
    }

    fn remove_martial_boss(&self, id: i32) {
        if let Ok(response) = self.world.execute(WorldCommand::RemoveBoss { boss_id: id }) {
            self.dispatch_world_response(&response);
        }
    }

    fn tick_solo_bout(&self, next_boss: &mut i32, bout: &mut SoloBout, now: u64) -> bool {
        let Some(player) = self.arena_fighter(bout.fighter, bout.zone) else {
            self.finish_solo_bout(bout, false, bout.boss.is_some(), now);
            return false;
        };
        if !Self::in_ring(&player) || now >= bout.deadline {
            self.finish_solo_bout(bout, false, bout.boss.is_some(), now);
            return false;
        }
        if let Some(id) = bout.boss {
            let won = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .martial_knockouts
                .remove(&(id, bout.fighter.id));
            if !won {
                return true;
            }
            self.remove_martial_boss(id);
            bout.boss = None;
            if let SoloKind::Congress { round, day, .. } = &mut bout.kind {
                let next_round = *round + 1;
                if self
                    .martial_player_mut(bout.fighter.session, |p| {
                        if p.item_time.martial_arts.day != *day {
                            return Err("Lượt của ngày cũ đã kết thúc.".to_owned());
                        }
                        p.item_time.martial_arts.round = next_round;
                        Ok(())
                    })
                    .is_err()
                {
                    self.finish_solo_bout(bout, false, false, now);
                    return false;
                }
                if usize::from(next_round) < OPPONENTS.len() {
                    *round = next_round;
                    bout.start_at = now + 10_000;
                    bout.deadline = now + MATCH_MS;
                    self.fighter_notice(
                        bout.fighter,
                        Self::notice(&format!(
                            "Đã thắng vòng {next_round}. Đối thủ kế tiếp xuất hiện sau 10 giây."
                        )),
                    );
                    return true;
                }
            }
            self.finish_solo_bout(bout, true, true, now);
            return false;
        }
        if now < bout.start_at {
            return true;
        }
        bout.boss = self.spawn_martial_opponent(bout, next_boss);
        if let Some(boss) = bout.boss {
            if let Err(err) = self.charge_solo_bout(bout) {
                self.fighter_notice(bout.fighter, Self::notice(&err));
                self.finish_solo_bout(bout, false, false, now);
                return false;
            }
            self.martial_targeting(bout.fighter, Some(PlayerId(i64::from(boss))));
            self.fighter_notice(
                bout.fighter,
                vec![encode_item_time(101, bout.deadline.saturating_sub(now))],
            );
            true
        } else {
            self.finish_solo_bout(bout, false, false, now);
            false
        }
    }

    fn charge_solo_bout(&self, bout: &mut SoloBout) -> Result<(), String> {
        let session = bout.fighter.session;
        let (player, bag_changed) = match &mut bout.kind {
            SoloKind::Congress {
                round,
                day,
                pay_with_ruby,
            } => {
                let Some(use_ruby) = pay_with_ruby.take() else {
                    return Ok(());
                };
                let fee = i64::from(*round) + 1;
                self.martial_player_mut(session, |p| {
                    let progress = p.item_time.martial_arts.for_day(*day);
                    if progress.chest_claimed || progress.round != *round {
                        return Err("Tiến độ Đại hội đã thay đổi.".to_owned());
                    }
                    if use_ruby {
                        if p.ruby < fee {
                            return Err("Không đủ hồng ngọc.".to_owned());
                        }
                        p.ruby -= fee;
                    } else {
                        if inventory_template_quantity(p, GOLD_BAR) < fee {
                            return Err("Không đủ thỏi vàng.".to_owned());
                        }
                        consume_inventory_template(p, GOLD_BAR, fee);
                    }
                    p.item_time.martial_arts = progress;
                    Ok(!use_ruby)
                })?
            }
            SoloKind::Super { paid, day, .. } => self.martial_player_mut(session, |p| {
                if *paid {
                    if p.gems < 1 {
                        return Err("Không đủ ngọc xanh.".to_owned());
                    }
                    p.gems -= 1;
                } else {
                    let mut progress = p.item_time.martial_arts.for_day(*day);
                    if progress.super_losses_today >= 3 {
                        return Err("Bạn đã hết vé miễn phí.".to_owned());
                    }
                    progress.super_losses_today += 1;
                    p.item_time.martial_arts = progress;
                }
                Ok(false)
            })?,
        };
        let mut messages = vec![encode_currency(&player, self.client_version(session.id))];
        if bag_changed && let Ok(bag) = encode_item_bag_update(&self.catalog(), &player) {
            messages.push(bag);
        }
        self.fighter_notice(bout.fighter, messages);
        Ok(())
    }

    fn finish_solo_bout(&self, bout: &SoloBout, won: bool, count: bool, now: u64) {
        if let Some(id) = bout.boss {
            self.remove_martial_boss(id);
            self.scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .martial_knockouts
                .retain(|&(boss, _)| boss != id);
        }
        if count && let SoloKind::Super { rival, paid, day } = &bout.kind {
            if won && !*paid && *day == black_ball_clock(now).day {
                let _ = self.martial_player_mut(bout.fighter.session, |player| {
                    let progress = &mut player.item_time.martial_arts;
                    if progress.day == *day {
                        progress.super_losses_today = progress.super_losses_today.saturating_sub(1);
                    }
                    Ok(())
                });
            }
            let player_id = bout.fighter.id;
            if let Err(err) = self.live_ops.mutate(|state| {
                let Some(&(challenger_rank, wins, losses)) = state.martial_ranks.get(&player_id.0)
                else {
                    return Err("Chưa có hạng".to_owned());
                };
                let Some(&(rival_rank, rival_wins, rival_losses)) =
                    state.martial_ranks.get(&rival.id.0)
                else {
                    return Err("Đối thủ đã mất hạng".to_owned());
                };
                if won {
                    state.martial_ranks.insert(
                        player_id.0,
                        (
                            challenger_rank.min(rival_rank),
                            wins.saturating_add(1),
                            losses,
                        ),
                    );
                    state.martial_ranks.insert(
                        rival.id.0,
                        (
                            challenger_rank.max(rival_rank),
                            rival_wins,
                            rival_losses.saturating_add(1),
                        ),
                    );
                } else {
                    state.martial_ranks.insert(
                        player_id.0,
                        (challenger_rank, wins, losses.saturating_add(1)),
                    );
                }
                Ok(())
            }) {
                self.fighter_notice(bout.fighter, Self::notice(&err));
            }
        }
        self.return_from_arena(
            bout.fighter,
            bout.zone,
            bout.zone.map_id,
            if won {
                "Bạn đã thắng Đại hội. Hãy quay lại gặp NPC."
            } else if count {
                "Bạn đã thua hoặc hết thời gian thi đấu."
            } else {
                "Trận đấu đã đóng."
            },
        );
    }
}
