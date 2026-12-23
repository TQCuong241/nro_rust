use super::{
    OpenNpcMenu, OpenNpcMenuContext, PendingInput, RuntimeHandler, SessionState,
    TUTORIAL_NPC_CON_MEO, insert_inventory_reward, unix_time_millis,
};
use crate::{
    logging::{self, Level},
    world_bosses::{
        KHI_BUBBLES_BOSS_ID, MR_POPO_BOSS_ID, THAN_MEO_KARIN_BOSS_ID, THAN_VU_TRU_BOSS_ID,
        THUONG_DE_BOSS_ID, TO_SU_KAIO_BOSS_ID, YAJIRO_BOSS_ID, duplicate_legacy_boss_definition,
        runtime_boss_instance_id,
    },
};
use nro_domain::{
    ItemOption, ItemTemplateId, MapId, NpcTemplateId, PlayerSnapshot, Position, PracticeState,
};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    InputFieldKind, TopEntry, encode_auto_training_status, encode_currency, encode_hide_npc,
    encode_input_form, encode_item_bag_update, encode_lucky_spin_result, encode_npc_menu,
    encode_power_potential_gain, encode_top_list, encode_tutorial, equipped_player_parts,
};
use nro_world::{WorldCommand, WorldError, WorldEvent, ZoneKey};

const KARIN_NPC_ID: i16 = 18;
const THUONG_DE_NPC_ID: i16 = 19;
const KAIO_NPC_ID: i16 = 20;
const TO_SU_KAIO_NPC_ID: i16 = 62;

const PRACTICE_TICK_INTERVAL_MS: u64 = 60_000;
const OFFLINE_MIN_MINUTES: u64 = 30;
const OFFLINE_MAX_MINUTES: u64 = 1_440;
const CDRD_MIN_POWER: i64 = 80_000_000_000;
const CDRD_DAILY_LIMIT: u8 = 3;
const LUCKY_SPIN_GOLD_COST: i64 = 10_000_000;

const AUTO_TRAIN_GUIDE: &str = "Tập luyện vẫn tiếp tục và sức mạnh, tiềm năng vẫn tăng khi đã ngoại tuyến\n\
Hiệu quả tập luyện như sau:\n\
- Thần Mèo Karin: 20 sức mạnh & tiềm năng mỗi phút\n\
- Yajirô: 40 sức mạnh & tiềm năng mỗi phút\n\
- Mr.PôPô: 80 sức mạnh & tiềm năng mỗi phút\n\
- Thượng Đế: 160 sức mạnh & tiềm năng mỗi phút\n\
- Khỉ Bubbles: 320 sức mạnh & tiềm năng mỗi phút\n\
- Thần Vũ Trụ: 640 sức mạnh & tiềm năng mỗi phút\n\
- Tổ sư Kaio: 1.280 sức mạnh & tiềm năng mỗi phút\n\
Nếu đăng ký tập tự động, sau hơn 30 phút ngoại tuyến con sẽ tự nhận thưởng khi đăng nhập lại (tốn 1 ngọc nếu không đứng tại khu vực luyện tập).";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PracticeMode {
    Practice,
    Challenge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ActivePracticeSession {
    pub(crate) mode: PracticeMode,
    pub(crate) tier: u8,
    pub(crate) canonical_boss_id: i32,
    pub(crate) runtime_boss_id: i32,
    pub(crate) npc_id: i16,
    pub(crate) map_id: MapId,
    pub(crate) last_tick_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KarinMenu {
    RootKarin,
    RootYajiro,
    RootMastered,
    CdrdBeanGift,
    AutoTrainConfirm,
    PracticeConfirm { tier: u8 },
    ChallengeConfirm { tier: u8 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ThuongDeMenu {
    RootMrPopo { can_challenge: bool },
    RootThuongDe,
    RootMastered,
    SnakeWayReturn { alive_mobs: usize },
    AutoTrainConfirm,
    PracticeConfirm { tier: u8 },
    ChallengeConfirm { tier: u8 },
    LuckySpinMenu,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KaioMenu {
    RootBubbles { can_challenge: bool },
    RootThanVuTru,
    RootMastered,
    AutoTrainConfirm,
    PracticeConfirm { tier: u8 },
    ChallengeConfirm { tier: u8 },
    SnakeWayMenu,
}

struct PracticeOpponent {
    name: &'static str,
    boss_id: i32,
    npc_id: i16,
    map_id: MapId,
    spawn_pos: Position,
    warp_player_to_map: bool,
}

fn practice_opponent(tier: u8) -> Option<PracticeOpponent> {
    match tier {
        0 => Some(PracticeOpponent {
            name: "Thần Mèo Karin",
            boss_id: THAN_MEO_KARIN_BOSS_ID,
            npc_id: KARIN_NPC_ID,
            map_id: MapId(46),
            spawn_pos: Position { x: 379, y: 408 },
            warp_player_to_map: false,
        }),
        1 => Some(PracticeOpponent {
            name: "Yajirô",
            boss_id: YAJIRO_BOSS_ID,
            npc_id: KARIN_NPC_ID,
            map_id: MapId(46),
            spawn_pos: Position { x: 300, y: 408 },
            warp_player_to_map: false,
        }),
        2 => Some(PracticeOpponent {
            name: "Mr.PôPô",
            boss_id: MR_POPO_BOSS_ID,
            npc_id: THUONG_DE_NPC_ID,
            map_id: MapId(45),
            spawn_pos: Position { x: 301, y: 408 },
            warp_player_to_map: false,
        }),
        3 => Some(PracticeOpponent {
            name: "Thượng Đế",
            boss_id: THUONG_DE_BOSS_ID,
            npc_id: THUONG_DE_NPC_ID,
            map_id: MapId(49),
            spawn_pos: Position { x: 829, y: 456 },
            warp_player_to_map: true,
        }),
        4 => Some(PracticeOpponent {
            name: "Khỉ Bubbles",
            boss_id: KHI_BUBBLES_BOSS_ID,
            npc_id: KAIO_NPC_ID,
            map_id: MapId(48),
            spawn_pos: Position { x: 315, y: 240 },
            warp_player_to_map: false,
        }),
        5 => Some(PracticeOpponent {
            name: "Thần Vũ Trụ",
            boss_id: THAN_VU_TRU_BOSS_ID,
            npc_id: KAIO_NPC_ID,
            map_id: MapId(48),
            spawn_pos: Position { x: 357, y: 240 },
            warp_player_to_map: false,
        }),
        6 => Some(PracticeOpponent {
            name: "Tổ sư Kaio",
            boss_id: TO_SU_KAIO_BOSS_ID,
            npc_id: TO_SU_KAIO_NPC_ID,
            map_id: MapId(50),
            spawn_pos: Position { x: 357, y: 336 },
            warp_player_to_map: false,
        }),
        _ => None,
    }
}

pub(crate) fn practice_tier_for_boss(canonical_boss_id: i32) -> Option<(u8, i16)> {
    match canonical_boss_id {
        THAN_MEO_KARIN_BOSS_ID | -357 => Some((0, KARIN_NPC_ID)),
        YAJIRO_BOSS_ID | -358 => Some((1, KARIN_NPC_ID)),
        MR_POPO_BOSS_ID => Some((2, THUONG_DE_NPC_ID)),
        THUONG_DE_BOSS_ID => Some((3, THUONG_DE_NPC_ID)),
        KHI_BUBBLES_BOSS_ID => Some((4, KAIO_NPC_ID)),
        THAN_VU_TRU_BOSS_ID => Some((5, KAIO_NPC_ID)),
        TO_SU_KAIO_BOSS_ID => Some((6, TO_SU_KAIO_NPC_ID)),
        _ => None,
    }
}

fn next_tier_unlock_message(new_progress: u8) -> String {
    match new_progress {
        1 => "Chúc mừng con đã vượt qua Thần Mèo Karin! Đã mở khóa luyện tập & thách đấu Yajirô (40 sức mạnh & tiềm năng/phút).".to_owned(),
        2 => "Chúc mừng con đã đánh bại Yajirô! Hãy bay lên Thần Điện gặp Thượng Đế để luyện tập cùng Mr.PôPô (80 sức mạnh & tiềm năng/phút).".to_owned(),
        3 => "Chúc mừng con đã vượt qua Mr.PôPô! Thượng Đế đã mở khóa thử thách tại Phòng tập thời gian (160 sức mạnh & tiềm năng/phút).".to_owned(),
        4 => "Chúc mừng con đã đánh bại Thượng Đế! Hãy đến Hành tinh Kaio gặp Thần Vũ Trụ để tập với Khỉ Bubbles (320 sức mạnh & tiềm năng/phút).".to_owned(),
        5 => "Chúc mừng con đã vượt qua Khỉ Bubbles! Đã mở khóa Thần Vũ Trụ (640 sức mạnh & tiềm năng/phút).".to_owned(),
        6 => "Chúc mừng con đã đánh bại Thần Vũ Trụ! Đã mở khóa Tổ sư Kaio (1.280 sức mạnh & tiềm năng/phút).".to_owned(),
        _ => "Chúc mừng con đã hoàn thành toàn bộ lộ trình luyện tập Thần Mèo - Thượng Đế - Kaio (1.280 sức mạnh & tiềm năng/phút)!".to_owned(),
    }
}

fn current_epoch_day(now_ms: u64) -> u32 {
    u32::try_from(now_ms / 86_400_000).unwrap_or(u32::MAX)
}

fn is_free_offline_practice_map(map_id: MapId) -> bool {
    matches!(map_id.0, 45..=50 | 111 | 116)
}

impl RuntimeHandler {
    fn open_menu_with_context(
        &self,
        session: SessionContext,
        map: MapId,
        npc: NpcTemplateId,
        title: &str,
        options: &[&str],
        context: OpenNpcMenuContext,
    ) -> Vec<Message> {
        let message = match encode_npc_menu(npc, title, options.iter().copied()) {
            Ok(msg) => msg,
            Err(error) => return Self::protocol_failure(session, "karin_practice_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(session.id, OpenNpcMenu { map, npc, context });
        vec![message]
    }

    fn auto_train_label(player: &PlayerSnapshot, now_ms: u64) -> &'static str {
        if player.practice().auto_train_registered || player.item_time.auto_training_active(now_ms)
        {
            "Hủy đăng\nký tập\ntự động"
        } else {
            "Đăng ký\ntập\ntự động"
        }
    }

    // -------------------------------------------------------------------------
    // NPC 18 (Thần Mèo Karin — Map 46)
    // -------------------------------------------------------------------------

    pub(crate) fn handle_open_karin_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let npc = NpcTemplateId(KARIN_NPC_ID);
        let now_ms = unix_time_millis();
        if player.practice().cdrd_status == 1 {
            let title = format!(
                "Hãy cầm lấy hai hạt đậu cuối cùng của ta đây\nCố giữ mình nhé {}!",
                player.name
            );
            return self.open_menu_with_context(
                session,
                player.map_id,
                npc,
                &title,
                &["Cảm ơn\nSư phụ"],
                OpenNpcMenuContext::Karin(KarinMenu::CdrdBeanGift),
            );
        }

        let auto_label = Self::auto_train_label(player, now_ms);
        match player.practice().progress {
            0 => self.open_menu_with_context(
                session,
                player.map_id,
                npc,
                "Muốn chiến thắng Tàu Pảy Pảy phải đánh bại được ta đã",
                &[
                    auto_label,
                    "Tập luyện\nvới\nThần Mèo",
                    "Thách đấu\nThần Mèo",
                    "Siêu Thần\nThủy",
                    "Từ chối",
                ],
                OpenNpcMenuContext::Karin(KarinMenu::RootKarin),
            ),
            1 => self.open_menu_with_context(
                session,
                player.map_id,
                npc,
                "Hãy đánh bại Yajirô sau đó bay theo cây Gậy Như Ý trên đỉnh tháp để đến Thần Điện gặp Thượng Đế",
                &[
                    auto_label,
                    "Tập luyện\nvới\nYajirô",
                    "Thách đấu\nYajirô",
                    "Tập luyện\nvới\nThần Mèo",
                    "Siêu Thần\nThủy",
                    "Từ chối",
                ],
                OpenNpcMenuContext::Karin(KarinMenu::RootYajiro),
            ),
            _ => self.open_menu_with_context(
                session,
                player.map_id,
                npc,
                "Con hãy bay theo cây Gậy Như Ý trên đỉnh tháp để đến Thần Điện gặp Thượng Đế\nCon rất xứng đáng làm đệ tử ông ấy.",
                &[
                    auto_label,
                    "Tập luyện\nvới\nThần Mèo",
                    "Tập luyện\nvới\nYajirô",
                    "Siêu Thần\nThủy",
                    "Từ chối",
                ],
                OpenNpcMenuContext::Karin(KarinMenu::RootMastered),
            ),
        }
    }

    pub(crate) fn handle_karin_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: KarinMenu,
        selection: usize,
    ) -> Vec<Message> {
        let npc = NpcTemplateId(KARIN_NPC_ID);
        match menu {
            KarinMenu::CdrdBeanGift => {
                if selection != 0 {
                    return Vec::new();
                }
                self.grant_cdrd_karin_beans(session)
            }
            KarinMenu::AutoTrainConfirm => {
                self.handle_auto_train_confirm(session, player, npc, selection)
            }
            KarinMenu::PracticeConfirm { tier } => {
                if selection == 0 {
                    self.start_practice_or_challenge(session, player, tier, PracticeMode::Practice)
                } else {
                    Vec::new()
                }
            }
            KarinMenu::ChallengeConfirm { tier } => {
                if selection == 0 {
                    self.start_practice_or_challenge(session, player, tier, PracticeMode::Challenge)
                } else {
                    Vec::new()
                }
            }
            KarinMenu::RootKarin => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::Karin(KarinMenu::AutoTrainConfirm),
                ),
                1 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Thần Mèo?\nTập luyện với ta sẽ tăng 20 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::Karin(KarinMenu::PracticeConfirm { tier: 0 }),
                ),
                2 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn thách đấu Thần Mèo?\nNếu thắng ta sẽ mở khóa tập luyện với Yajirô (40 sức mạnh & tiềm năng mỗi phút)",
                    &["Đồng ý\ngiao đấu", "Không\nđồng ý"],
                    OpenNpcMenuContext::Karin(KarinMenu::ChallengeConfirm { tier: 0 }),
                ),
                3 => self.handle_super_divine_water_reward_guarded(session),
                _ => Vec::new(),
            },
            KarinMenu::RootYajiro => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::Karin(KarinMenu::AutoTrainConfirm),
                ),
                1 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Yajirô?\nTập luyện với hắn sẽ tăng 40 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::Karin(KarinMenu::PracticeConfirm { tier: 1 }),
                ),
                2 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn thách đấu với Yajirô?\nNếu thắng hắn sẽ mở khóa luyện tập trên Thần Điện (80 sức mạnh & tiềm năng mỗi phút)",
                    &["Đồng ý\ngiao đấu", "Không\nđồng ý"],
                    OpenNpcMenuContext::Karin(KarinMenu::ChallengeConfirm { tier: 1 }),
                ),
                3 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Thần Mèo?\nTập luyện với ta sẽ tăng 20 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::Karin(KarinMenu::PracticeConfirm { tier: 0 }),
                ),
                4 => self.handle_super_divine_water_reward_guarded(session),
                _ => Vec::new(),
            },
            KarinMenu::RootMastered => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::Karin(KarinMenu::AutoTrainConfirm),
                ),
                1 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Thần Mèo?\nTập luyện với ta sẽ tăng 20 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::Karin(KarinMenu::PracticeConfirm { tier: 0 }),
                ),
                2 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Yajirô?\nTập luyện với hắn sẽ tăng 40 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::Karin(KarinMenu::PracticeConfirm { tier: 1 }),
                ),
                3 => self.handle_super_divine_water_reward_guarded(session),
                _ => Vec::new(),
            },
        }
    }

    fn grant_cdrd_karin_beans(&self, session: SessionContext) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let res = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            if active.practice().cdrd_status != 1 {
                return Self::notice("Con đã nhận đậu thần của Thần Mèo rồi!");
            }
            let mut candidate = active.as_ref().clone();
            // Fix C# qty=1 bug: dialogue promises two Senzu beans (item 63 = Đậu thần cấp 5).
            if let Err(err) = insert_inventory_reward(
                &self.catalog(),
                &mut candidate,
                ItemTemplateId(63),
                2_i64,
                Vec::new(),
                now_ms,
            ) {
                Some(err)
            } else {
                candidate.practice_mut().cdrd_status = 2;
                active.replace_dirty(candidate);
                None
            }
        };
        if let Some(err) = res {
            return Self::notice(err);
        }
        let Some(active_p) = self.active_player(session.id) else {
            return Vec::new();
        };
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "cdrd_karin_beans", &err),
        }
        responses.extend(Self::notice(
            "Bạn nhận được 2 hạt Đậu thần cấp 5 từ Thần Mèo Karin! Hãy bay xuống chân tháp tiếp tục hành trình.",
        ));
        responses
    }

    // -------------------------------------------------------------------------
    // Guarded Siêu Thần Thủy (item 727) reward at Karin
    // -------------------------------------------------------------------------

    pub(crate) fn handle_super_divine_water_reward_guarded(
        &self,
        session: SessionContext,
    ) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let item_id = ItemTemplateId(727);
        let res: Result<(), &'static str> = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let defeated_karin = active.practice().progress >= 1
                || active.main_task.id > 10
                || (active.main_task.id == 10 && active.main_task.index >= 1);
            if !defeated_karin {
                Err("Con cần đánh thắng Thần Mèo Karin trước khi nhận Nước Siêu Thần Thủy!")
            } else if active.practice().super_divine_water_claimed {
                Err("Con đã nhận Nước Siêu Thần Thủy từ Thần Mèo rồi!")
            } else if active
                .inventory
                .iter()
                .chain(active.box_items.iter())
                .any(|stack| stack.template_id == item_id && stack.quantity > 0)
            {
                Err("Con đang giữ sẵn Nước Siêu Thần Thủy trong hành trang hoặc rương đồ!")
            } else {
                let mut candidate = active.as_ref().clone();
                let options = vec![ItemOption {
                    option_id: 93,
                    param: 30,
                }];
                match insert_inventory_reward(
                    &self.catalog(),
                    &mut candidate,
                    item_id,
                    1,
                    options,
                    now_ms,
                ) {
                    Ok(()) => {
                        candidate.practice_mut().super_divine_water_claimed = true;
                        active.replace_dirty(candidate);
                        Ok(())
                    }
                    Err(err) => Err(err),
                }
            }
        };

        if let Err(err) = res {
            return Self::notice(err);
        }
        let Some(active_p) = self.active_player(session.id) else {
            return Vec::new();
        };
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "stt_bag", &err),
        }
        responses.extend(Self::notice("Bạn nhận được 1 bình Nước Siêu Thần Thủy!"));
        responses
    }

    // -------------------------------------------------------------------------
    // NPC 19 (Thượng Đế — Map 45 Thần điện & Map 141 Con đường rắn độc)
    // -------------------------------------------------------------------------

    pub(crate) fn handle_open_thuong_de_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let npc = NpcTemplateId(THUONG_DE_NPC_ID);
        if player.map_id == MapId(141) {
            let alive_mobs = self.zone_alive_mob_count(ZoneKey {
                map_id: player.map_id,
                zone_id: player.zone_id,
            });
            if alive_mobs == 0 {
                return self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Hãy nắm lấy tay ta mau !",
                    &["Về\nthần điện", "Từ chối"],
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::SnakeWayReturn { alive_mobs: 0 }),
                );
            }
            let title = format!(
                "Đánh hết quái đi rồi tính tiếp !\nHiện còn {alive_mobs} quái vật trên Con đường rắn độc."
            );
            return self.open_menu_with_context(
                session,
                player.map_id,
                npc,
                &title,
                &["OK", "Rời sớm\nvề Kaio"],
                OpenNpcMenuContext::ThuongDe(ThuongDeMenu::SnakeWayReturn { alive_mobs }),
            );
        }

        let now_ms = unix_time_millis();
        let auto_label = Self::auto_train_label(player, now_ms);
        match player.practice().progress {
            0..=2 => {
                let can_challenge = player.practice().progress == 2;
                let title = if can_challenge {
                    "PôPô là đệ tử của ta, luyện tập với PôPô con sẽ có thêm nhiều kinh nghiệm.\nĐánh bại được PôPô ta sẽ dạy võ công cho con tại Phòng tập thời gian."
                } else {
                    "Con hãy đánh bại Thần Mèo và Yajirô ở Tháp Karin trước để mở khóa thách đấu tại Thần Điện."
                };
                if can_challenge {
                    self.open_menu_with_context(
                        session,
                        player.map_id,
                        npc,
                        title,
                        &[
                            auto_label,
                            "Tập luyện\nvới\nMr.PôPô",
                            "Thách đấu\nvới\nMr.PôPô",
                            "Đến\nKaio",
                            "Vòng quay\nMay mắn",
                            "Top\nVòng quay",
                            "Từ chối",
                        ],
                        OpenNpcMenuContext::ThuongDe(ThuongDeMenu::RootMrPopo {
                            can_challenge: true,
                        }),
                    )
                } else {
                    self.open_menu_with_context(
                        session,
                        player.map_id,
                        npc,
                        title,
                        &[
                            auto_label,
                            "Đến\nKaio",
                            "Vòng quay\nMay mắn",
                            "Top\nVòng quay",
                            "Từ chối",
                        ],
                        OpenNpcMenuContext::ThuongDe(ThuongDeMenu::RootMrPopo {
                            can_challenge: false,
                        }),
                    )
                }
            }
            3 => self.open_menu_with_context(
                session,
                player.map_id,
                npc,
                "Từ nay con sẽ là đệ tử của ta. Ta sẽ truyền cho con tất cả tuyệt kĩ tại Phòng tập thời gian.",
                &[
                    auto_label,
                    "Tập luyện\nvới\nThượng Đế",
                    "Thách đấu\nvới\nThượng Đế",
                    "Đến\nKaio",
                    "Vòng quay\nMay mắn",
                    "Top\nVòng quay",
                    "Từ chối",
                ],
                OpenNpcMenuContext::ThuongDe(ThuongDeMenu::RootThuongDe),
            ),
            _ => self.open_menu_with_context(
                session,
                player.map_id,
                npc,
                "Con cần ta giúp việc gì?",
                &[
                    auto_label,
                    "Tập luyện\nvới\nMr.PôPô",
                    "Tập luyện\nvới\nThượng Đế",
                    "Đến\nKaio",
                    "Vòng quay\nMay mắn",
                    "Top\nVòng quay",
                    "Từ chối",
                ],
                OpenNpcMenuContext::ThuongDe(ThuongDeMenu::RootMastered),
            ),
        }
    }

    pub(crate) fn handle_thuong_de_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: ThuongDeMenu,
        selection: usize,
    ) -> Vec<Message> {
        let npc = NpcTemplateId(THUONG_DE_NPC_ID);
        match menu {
            ThuongDeMenu::SnakeWayReturn { alive_mobs } => {
                if alive_mobs == 0 {
                    if selection == 0 {
                        {
                            let mut sessions = self.sessions.lock().expect("session state poisoned");
                            if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id)
                            {
                                active.practice_mut().cdrd_status = 1;
                                active.mark_dirty();
                            }
                        }
                        let mut responses = self.handle_npc_map_change(session, player, MapId(45));
                        responses.extend(Self::notice(
                            "Hãy xuống Tháp Karin gặp Thần Mèo Karin để nhận đậu thần!",
                        ));
                        responses
                    } else {
                        Vec::new()
                    }
                } else if selection == 1 {
                    let mut responses = self.handle_npc_map_change(session, player, MapId(48));
                    responses.extend(Self::notice(
                        "Bạn đã rời sớm Con đường rắn độc và quay về Hành tinh Kaio.",
                    ));
                    responses
                } else {
                    Vec::new()
                }
            }
            ThuongDeMenu::AutoTrainConfirm => {
                self.handle_auto_train_confirm(session, player, npc, selection)
            }
            ThuongDeMenu::PracticeConfirm { tier } => {
                if selection == 0 {
                    self.start_practice_or_challenge(session, player, tier, PracticeMode::Practice)
                } else {
                    Vec::new()
                }
            }
            ThuongDeMenu::ChallengeConfirm { tier } => {
                if selection == 0 {
                    self.start_practice_or_challenge(session, player, tier, PracticeMode::Challenge)
                } else {
                    Vec::new()
                }
            }
            ThuongDeMenu::LuckySpinMenu => match selection {
                0 => self.handle_lucky_spin(session, 1),
                1 => self.handle_lucky_spin(session, 10),
                2 => self.handle_lucky_spin_top(session, player),
                _ => Vec::new(),
            },
            ThuongDeMenu::RootMrPopo { can_challenge: true } => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::AutoTrainConfirm),
                ),
                1 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Mr.PôPô?\nTập luyện sẽ tăng 80 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::PracticeConfirm { tier: 2 }),
                ),
                2 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn thách đấu Mr.PôPô?\nNếu thắng sẽ mở khóa Phòng tập thời gian với Thượng Đế (160 sức mạnh & tiềm năng/phút)",
                    &["Đồng ý\ngiao đấu", "Không\nđồng ý"],
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::ChallengeConfirm { tier: 2 }),
                ),
                3 => self.handle_npc_map_change(session, player, MapId(48)),
                4 => self.open_lucky_spin_menu(session, player),
                5 => self.handle_lucky_spin_top(session, player),
                _ => Vec::new(),
            },
            ThuongDeMenu::RootMrPopo {
                can_challenge: false,
            } => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::AutoTrainConfirm),
                ),
                1 => self.handle_npc_map_change(session, player, MapId(48)),
                2 => self.open_lucky_spin_menu(session, player),
                3 => self.handle_lucky_spin_top(session, player),
                _ => Vec::new(),
            },
            ThuongDeMenu::RootThuongDe => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::AutoTrainConfirm),
                ),
                1 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn vào Phòng tập thời gian tập luyện với Thượng Đế?\nTập luyện sẽ tăng 160 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::PracticeConfirm { tier: 3 }),
                ),
                2 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn thách đấu Thượng Đế tại Phòng tập thời gian?\nNếu thắng sẽ mở khóa Khỉ Bubbles trên Hành tinh Kaio (320 sức mạnh & tiềm năng/phút)",
                    &["Đồng ý\ngiao đấu", "Không\nđồng ý"],
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::ChallengeConfirm { tier: 3 }),
                ),
                3 => self.handle_npc_map_change(session, player, MapId(48)),
                4 => self.open_lucky_spin_menu(session, player),
                5 => self.handle_lucky_spin_top(session, player),
                _ => Vec::new(),
            },
            ThuongDeMenu::RootMastered => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::AutoTrainConfirm),
                ),
                1 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Mr.PôPô?\nTập luyện sẽ tăng 80 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::PracticeConfirm { tier: 2 }),
                ),
                2 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn vào Phòng tập thời gian tập luyện với Thượng Đế?\nTập luyện sẽ tăng 160 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::ThuongDe(ThuongDeMenu::PracticeConfirm { tier: 3 }),
                ),
                3 => self.handle_npc_map_change(session, player, MapId(48)),
                4 => self.open_lucky_spin_menu(session, player),
                5 => self.handle_lucky_spin_top(session, player),
                _ => Vec::new(),
            },
        }
    }

    // -------------------------------------------------------------------------
    // NPC 20 (Thần Vũ Trụ — Map 48 Hành tinh Kaio)
    // -------------------------------------------------------------------------

    pub(crate) fn handle_open_kaio_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let npc = NpcTemplateId(KAIO_NPC_ID);
        let now_ms = unix_time_millis();
        let auto_label = Self::auto_train_label(player, now_ms);
        match player.practice().progress {
            0..=4 => {
                let can_challenge = player.practice().progress == 4;
                if can_challenge {
                    self.open_menu_with_context(
                        session,
                        player.map_id,
                        npc,
                        "Muốn trở thành đệ tử của ta, con hãy bắt kịp Khỉ Bubbles trước đã!",
                        &[
                            auto_label,
                            "Tập luyện\nKhỉ Bubbles",
                            "Thách đấu\nKhỉ Bubbles",
                            "Về\nthần điện",
                            "Thánh địa\nKaio",
                            "Con đường\nrắn độc",
                            "Từ chối",
                        ],
                        OpenNpcMenuContext::Kaio(KaioMenu::RootBubbles {
                            can_challenge: true,
                        }),
                    )
                } else {
                    self.open_menu_with_context(
                        session,
                        player.map_id,
                        npc,
                        "Ta sẽ đưa con đi.",
                        &[
                            auto_label,
                            "Về\nthần điện",
                            "Thánh địa\nKaio",
                            "Con đường\nrắn độc",
                            "Từ chối",
                        ],
                        OpenNpcMenuContext::Kaio(KaioMenu::RootBubbles {
                            can_challenge: false,
                        }),
                    )
                }
            }
            5 => self.open_menu_with_context(
                session,
                player.map_id,
                npc,
                "Con rất có tố chất! Hãy luyện tập hoặc thách đấu trực tiếp với ta!",
                &[
                    auto_label,
                    "Tập luyện\nThần Vũ Trụ",
                    "Thách đấu\nThần Vũ Trụ",
                    "Về\nthần điện",
                    "Thánh địa\nKaio",
                    "Con đường\nrắn độc",
                    "Từ chối",
                ],
                OpenNpcMenuContext::Kaio(KaioMenu::RootThanVuTru),
            ),
            _ => self.open_menu_with_context(
                session,
                player.map_id,
                npc,
                "Con đã sẵn sàng bước lên Thánh địa Kaio hoặc đi Con đường rắn độc!",
                &[
                    auto_label,
                    "Tập luyện\nKhỉ Bubbles",
                    "Tập luyện\nThần Vũ Trụ",
                    "Về\nthần điện",
                    "Thánh địa\nKaio",
                    "Con đường\nrắn độc",
                    "Từ chối",
                ],
                OpenNpcMenuContext::Kaio(KaioMenu::RootMastered),
            ),
        }
    }

    pub(crate) fn handle_kaio_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: KaioMenu,
        selection: usize,
    ) -> Vec<Message> {
        let npc = NpcTemplateId(KAIO_NPC_ID);
        match menu {
            KaioMenu::AutoTrainConfirm => {
                self.handle_auto_train_confirm(session, player, npc, selection)
            }
            KaioMenu::PracticeConfirm { tier } => {
                if selection == 0 {
                    self.start_practice_or_challenge(session, player, tier, PracticeMode::Practice)
                } else {
                    Vec::new()
                }
            }
            KaioMenu::ChallengeConfirm { tier } => {
                if selection == 0 {
                    self.start_practice_or_challenge(session, player, tier, PracticeMode::Challenge)
                } else {
                    Vec::new()
                }
            }
            KaioMenu::SnakeWayMenu => self.handle_snake_way_menu_selection(session, player, selection),
            KaioMenu::RootBubbles { can_challenge: true } => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::Kaio(KaioMenu::AutoTrainConfirm),
                ),
                1 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Khỉ Bubbles?\nTập luyện sẽ tăng 320 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::Kaio(KaioMenu::PracticeConfirm { tier: 4 }),
                ),
                2 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn thách đấu Khỉ Bubbles?\nNếu thắng sẽ mở khóa Thần Vũ Trụ (640 sức mạnh & tiềm năng/phút)",
                    &["Đồng ý\ngiao đấu", "Không\nđồng ý"],
                    OpenNpcMenuContext::Kaio(KaioMenu::ChallengeConfirm { tier: 4 }),
                ),
                3 => self.handle_npc_map_change(session, player, MapId(45)),
                4 => self.handle_npc_map_change(session, player, MapId(50)),
                5 => self.open_snake_way_menu(session, player),
                _ => Vec::new(),
            },
            KaioMenu::RootBubbles {
                can_challenge: false,
            } => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::Kaio(KaioMenu::AutoTrainConfirm),
                ),
                1 => self.handle_npc_map_change(session, player, MapId(45)),
                2 => self.handle_npc_map_change(session, player, MapId(50)),
                3 => self.open_snake_way_menu(session, player),
                _ => Vec::new(),
            },
            KaioMenu::RootThanVuTru => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::Kaio(KaioMenu::AutoTrainConfirm),
                ),
                1 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Thần Vũ Trụ?\nTập luyện sẽ tăng 640 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::Kaio(KaioMenu::PracticeConfirm { tier: 5 }),
                ),
                2 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn thách đấu Thần Vũ Trụ?\nNếu thắng sẽ mở khóa Tổ sư Kaio (1.280 sức mạnh & tiềm năng/phút)",
                    &["Đồng ý\ngiao đấu", "Không\nđồng ý"],
                    OpenNpcMenuContext::Kaio(KaioMenu::ChallengeConfirm { tier: 5 }),
                ),
                3 => self.handle_npc_map_change(session, player, MapId(45)),
                4 => self.handle_npc_map_change(session, player, MapId(50)),
                5 => self.open_snake_way_menu(session, player),
                _ => Vec::new(),
            },
            KaioMenu::RootMastered => match selection {
                0 => self.open_or_cancel_auto_train(
                    session,
                    player,
                    npc,
                    OpenNpcMenuContext::Kaio(KaioMenu::AutoTrainConfirm),
                ),
                1 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Khỉ Bubbles?\nTập luyện sẽ tăng 320 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::Kaio(KaioMenu::PracticeConfirm { tier: 4 }),
                ),
                2 => self.open_menu_with_context(
                    session,
                    player.map_id,
                    npc,
                    "Con có chắc muốn tập luyện với Thần Vũ Trụ?\nTập luyện sẽ tăng 640 sức mạnh & tiềm năng mỗi phút",
                    &["Đồng ý\nluyện tập", "Không\nđồng ý"],
                    OpenNpcMenuContext::Kaio(KaioMenu::PracticeConfirm { tier: 5 }),
                ),
                3 => self.handle_npc_map_change(session, player, MapId(45)),
                4 => self.handle_npc_map_change(session, player, MapId(50)),
                5 => self.open_snake_way_menu(session, player),
                _ => Vec::new(),
            },
        }
    }

    // -------------------------------------------------------------------------
    // Con đường rắn độc (CDRD — Map 48 -> 141)
    // -------------------------------------------------------------------------

    fn open_snake_way_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let npc = NpcTemplateId(KAIO_NPC_ID);
        self.open_menu_with_context(
            session,
            player.map_id,
            npc,
            "Hãy mau trở về bằng Con đường rắn độc!\nBọn Xayda đã đến Trái Đất!",
            &["Chọn\ncấp độ", "Thành tích\nBang", "Từ chối"],
            OpenNpcMenuContext::Kaio(KaioMenu::SnakeWayMenu),
        )
    }

    fn handle_snake_way_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        match selection {
            0 => {
                if player.clan_id.is_none() {
                    return Self::notice("Cần tham gia bang hội để đi Con đường rắn độc!");
                }
                if player.power < CDRD_MIN_POWER {
                    return Self::notice("Yêu cầu sức mạnh trên 80 tỉ để đi Con đường rắn độc!");
                }
                let today = current_epoch_day(unix_time_millis());
                let entries_today = if player.practice().cdrd_day == today {
                    player.practice().cdrd_entries_today
                } else {
                    0
                };
                if entries_today >= CDRD_DAILY_LIMIT {
                    return Self::notice(
                        "Lượt đi Con đường rắn độc hôm nay đã hết (tối đa 3 lượt/ngày), mai hãy quay lại!",
                    );
                }
                let form = match encode_input_form(
                    "Con đường rắn độc",
                    [("Hãy chọn cấp độ 1-110", InputFieldKind::Numeric)],
                ) {
                    Ok(msg) => msg,
                    Err(error) => {
                        return Self::protocol_failure(session, "snake_way_level_form", &error);
                    }
                };
                self.pending_inputs
                    .lock()
                    .expect("pending input registry poisoned")
                    .insert(session.id, PendingInput::SnakeWayLevel);
                vec![form]
            }
            1 => {
                let today = current_epoch_day(unix_time_millis());
                let used = if player.practice().cdrd_day == today {
                    player.practice().cdrd_entries_today
                } else {
                    0
                };
                let remaining = CDRD_DAILY_LIMIT.saturating_sub(used);
                Self::notice(&format!(
                    "Con đường rắn độc: còn {remaining}/{CDRD_DAILY_LIMIT} lượt hôm nay. Yêu cầu có Bang hội và sức mạnh >= 80 tỉ."
                ))
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn handle_snake_way_level_submission(
        &self,
        session: SessionContext,
        values: &[String],
    ) -> Vec<Message> {
        let [raw_level] = values else {
            return Self::notice("Biểu mẫu cấp độ Con đường rắn độc không hợp lệ");
        };
        let Ok(level) = raw_level.trim().parse::<u8>() else {
            return Self::notice("Cấp độ Con đường rắn độc phải là số từ 1 đến 110");
        };
        if !(1..=110).contains(&level) {
            return Self::notice("Cấp độ Con đường rắn độc chỉ từ 1 đến 110");
        }
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước");
        };
        if player.clan_id.is_none() {
            return Self::notice("Cần tham gia bang hội để đi Con đường rắn độc!");
        }
        if player.power < CDRD_MIN_POWER {
            return Self::notice("Yêu cầu sức mạnh trên 80 tỉ để đi Con đường rắn độc!");
        }
        let today = current_epoch_day(unix_time_millis());
        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let practice = active.practice_mut();
            let used = if practice.cdrd_day == today {
                practice.cdrd_entries_today
            } else {
                0
            };
            if used >= CDRD_DAILY_LIMIT {
                return Self::notice("Lượt đi Con đường rắn độc hôm nay đã hết, mai hãy quay lại!");
            }
            practice.cdrd_day = today;
            practice.cdrd_entries_today = used.saturating_add(1);
            practice.cdrd_status = 0;
            active.mark_dirty();
        }
        let mut responses = self.handle_npc_map_change(session, &player, MapId(141));
        responses.extend(Self::notice(&format!(
            "Đã bước vào Con đường rắn độc cấp {level}! Hãy tiêu diệt toàn bộ quái rồi gặp Thượng Đế để về Thần Điện."
        )));
        responses
    }

    fn zone_alive_mob_count(&self, zone: ZoneKey) -> usize {
        self.world
            .execute(WorldCommand::InspectZoneMobs { zone })
            .ok()
            .and_then(|resp| {
                resp.updates.into_iter().find_map(|update| match update.event {
                    WorldEvent::ZoneMobSummary { alive_mobs, .. } => Some(alive_mobs),
                    _ => None,
                })
            })
            .unwrap_or(0)
    }

    // -------------------------------------------------------------------------
    // Auto-Train registration / cancellation & Offline > 30m Reward on Login
    // -------------------------------------------------------------------------

    fn open_or_cancel_auto_train(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
        confirm_ctx: OpenNpcMenuContext,
    ) -> Vec<Message> {
        let now_ms = unix_time_millis();
        if player.practice().auto_train_registered || player.item_time.auto_training_active(now_ms)
        {
            {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
                    active.practice_mut().auto_train_registered = false;
                    active.item_time.clear_auto_training(now_ms);
                    active.mark_dirty();
                }
            }
            let mut responses = vec![encode_auto_training_status(false)];
            if let Ok(say) = encode_tutorial(
                TUTORIAL_NPC_CON_MEO,
                "Con đã hủy thành công đăng ký tập tự động!\nTừ giờ muốn tập ngoại tuyến hãy tự đến khu vực luyện tập trước.",
                None,
            ) {
                responses.push(say);
            }
            return responses;
        }
        let rate = player.practice().rate_per_minute();
        let title = format!(
            "Đăng ký để mỗi khi ngoại tuyến quá 30 phút, con sẽ được tự động luyện tập với tốc độ\n{rate} sức mạnh & tiềm năng mỗi phút"
        );
        self.open_menu_with_context(
            session,
            player.map_id,
            npc,
            &title,
            &["Hướng\ndẫn\nthêm", "Đồng ý\n1 ngọc\nmỗi lần", "Không\nĐồng ý"],
            confirm_ctx,
        )
    }

    fn handle_auto_train_confirm(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
        selection: usize,
    ) -> Vec<Message> {
        let avatar = self.catalog().npcs.get(&npc).map(|n| n.avatar);
        match selection {
            0 => encode_tutorial(TUTORIAL_NPC_CON_MEO, AUTO_TRAIN_GUIDE, avatar)
                .map(|msg| vec![msg])
                .unwrap_or_default(),
            1 => {
                let now_ms = unix_time_millis();
                {
                    let mut sessions = self.sessions.lock().expect("session state poisoned");
                    let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                        return Vec::new();
                    };
                    active.practice_mut().auto_train_registered = true;
                    active.practice_mut().auto_train_map_id = player.map_id.0;
                    active.item_time.activate_auto_training(OFFLINE_MAX_MINUTES, now_ms);
                    active.mark_dirty();
                }
                let mut responses = vec![encode_auto_training_status(true)];
                if let Ok(say) = encode_tutorial(
                    TUTORIAL_NPC_CON_MEO,
                    "Từ giờ, sau hơn 30 phút ngoại tuyến con sẽ được tự động luyện tập!",
                    avatar,
                ) {
                    responses.push(say);
                }
                responses
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn apply_offline_practice_reward_on_login(
        &self,
        session: SessionContext,
        now_ms: u64,
    ) -> Vec<Message> {
        let outcome = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let practice = active.practice();
            if practice.last_logout_ms == 0 || now_ms <= practice.last_logout_ms {
                return Vec::new();
            }
            let offline_minutes = now_ms.saturating_sub(practice.last_logout_ms) / 60_000;
            if offline_minutes <= OFFLINE_MIN_MINUTES {
                return Vec::new();
            }
            let on_free_map = is_free_offline_practice_map(active.map_id);
            let auto_enabled = practice.auto_train_registered
                || active.item_time.auto_training_active(now_ms);
            if !on_free_map && !auto_enabled {
                return Vec::new();
            }

            let claimed_minutes = offline_minutes.min(OFFLINE_MAX_MINUTES);
            let mut charged_currency = false;
            if !on_free_map {
                if active.gems >= 1 {
                    active.gems -= 1;
                    charged_currency = true;
                } else if active.ruby >= 1 {
                    active.ruby -= 1;
                    charged_currency = true;
                } else {
                    active.practice_mut().last_logout_ms = now_ms;
                    active.mark_dirty();
                    return Self::notice(
                        "Không đủ 1 ngọc để nhận thưởng tự động luyện tập ngoại tuyến ngoài khu vực luyện tập!",
                    );
                }
            }

            let gain = practice
                .rate_per_minute()
                .saturating_mul(i64::try_from(claimed_minutes).unwrap_or(0));
            active.power = active.power.saturating_add(gain);
            active.potential = active.potential.saturating_add(gain);
            active.practice_mut().last_logout_ms = now_ms;
            active.mark_dirty();
            (
                active.as_ref().clone(),
                gain,
                claimed_minutes,
                charged_currency,
            )
        };

        let (player, gain, claimed_minutes, charged_currency) = outcome;
        let mut responses = Vec::new();
        if charged_currency {
            responses.push(encode_currency(&player, self.client_version(session.id)));
        }
        if gain > 0 {
            responses.push(encode_power_potential_gain(gain));
            let text = format!(
                "Bạn tăng được {gain} sức mạnh và {gain} tiềm năng trong thời gian {claimed_minutes} phút tập luyện ngoại tuyến!"
            );
            if let Ok(say) = encode_tutorial(TUTORIAL_NPC_CON_MEO, &text, None) {
                responses.push(say);
            }
        }
        responses
    }

    // -------------------------------------------------------------------------
    // Spawning Practice / Challenge Bosses, Live 60s Tick, & Challenge Unlock
    // -------------------------------------------------------------------------

    pub(crate) fn start_practice_or_challenge(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        tier: u8,
        mode: PracticeMode,
    ) -> Vec<Message> {
        let Some(opponent) = practice_opponent(tier) else {
            return Self::notice("Đối thủ luyện tập không hợp lệ.");
        };

        let mut responses = Vec::new();
        let effective_player = if opponent.warp_player_to_map && player.map_id != opponent.map_id {
            responses.extend(self.handle_npc_map_change(session, player, opponent.map_id));
            match self.active_player(session.id) {
                Some(updated) => *updated,
                None => return responses,
            }
        } else {
            player.clone()
        };

        let Some(runtime_boss_id) = self.spawn_practice_boss(
            &effective_player,
            opponent.boss_id,
            opponent.map_id,
            opponent.spawn_pos,
        ) else {
            responses.extend(Self::notice(&format!(
                "Không thể gọi {} lúc này, hãy thử lại!",
                opponent.name
            )));
            return responses;
        };

        let now_ms = unix_time_millis();
        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .active_practices
            .insert(
                session.id,
                ActivePracticeSession {
                    mode,
                    tier,
                    canonical_boss_id: opponent.boss_id,
                    runtime_boss_id,
                    npc_id: opponent.npc_id,
                    map_id: opponent.map_id,
                    last_tick_ms: now_ms,
                },
            );

        // Match C# Practice_Handler: hide the map NPC while fighting its boss form.
        responses.push(encode_hide_npc(opponent.npc_id, true));

        let avatar = self
            .catalog()
            .npcs
            .get(&NpcTemplateId(opponent.npc_id))
            .map(|npc| npc.avatar);
        let rate = PracticeState::rate_for_tier(tier);
        let message = match mode {
            PracticeMode::Practice => format!(
                "Bắt đầu tập luyện với {}! Mỗi phút sẽ nhận {rate} sức mạnh và {rate} tiềm năng.",
                opponent.name
            ),
            PracticeMode::Challenge => format!(
                "Bắt đầu thách đấu với {}! Hãy đánh thắng để mở khóa bậc luyện tập tiếp theo!",
                opponent.name
            ),
        };
        if let Ok(tutorial) = encode_tutorial(TUTORIAL_NPC_CON_MEO, &message, avatar) {
            responses.push(tutorial);
        }
        responses
    }

    pub(crate) fn spawn_practice_boss(
        &self,
        player: &PlayerSnapshot,
        canonical_id: i32,
        expected_map: MapId,
        spawn_pos: Position,
    ) -> Option<i32> {
        if player.map_id != expected_map {
            return None;
        }
        let zone_index = usize::try_from(player.zone_id.0.max(0)).unwrap_or(0);
        let runtime_id = runtime_boss_instance_id(canonical_id, zone_index);
        let target_zone = ZoneKey {
            map_id: player.map_id,
            zone_id: player.zone_id,
        };

        if let Ok(inspect) = self.world.execute(WorldCommand::InspectBosses) {
            let already_alive = inspect.updates.iter().any(|update| {
                matches!(
                    update.event,
                    WorldEvent::BossJoined {
                        boss_id,
                        zone,
                        hp,
                        ..
                    } if boss_id == runtime_id && zone == target_zone && hp > 0
                )
            });
            if already_alive {
                return Some(runtime_id);
            }
        }

        let catalog = self.catalog();
        let mut definition =
            match duplicate_legacy_boss_definition(&catalog, canonical_id, runtime_id) {
                Ok(def) => def,
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "boss",
                        "practice_boss_definition_failed",
                        &[
                            ("canonical_id", canonical_id.to_string()),
                            ("error", error),
                        ],
                    );
                    return None;
                }
            };
        definition.notify_disabled = true;
        definition.zone_01_spawn_disabled = false;
        for phase in &mut definition.phases {
            phase.map_id = expected_map;
            phase.candidate_map_ids = vec![expected_map];
            phase.respawn_delay_ms = u64::MAX;
        }

        let mut updates = match self
            .world
            .execute(WorldCommand::DespawnBoss { boss_id: runtime_id })
        {
            Ok(response) => response.updates,
            Err(WorldError::BossNotFound(_)) => Vec::new(),
            Err(_) => Vec::new(),
        };
        let _ = self
            .world
            .execute(WorldCommand::RemoveBoss { boss_id: runtime_id });
        if let Err(error) = self
            .world
            .execute(WorldCommand::RegisterBoss { definition })
        {
            logging::event(
                Level::Warn,
                "boss",
                "practice_boss_register_failed",
                &[
                    ("boss_id", runtime_id.to_string()),
                    ("error", error.to_string()),
                ],
            );
            return None;
        }
        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .world_boss_instances
            .insert(runtime_id, canonical_id);

        match self.world.execute(WorldCommand::SpawnBoss {
            boss_id: runtime_id,
            map_id: expected_map,
            preferred_zone: Some(player.zone_id),
            position: Some(spawn_pos),
        }) {
            Ok(spawned) => {
                updates.extend(spawned.updates);
                self.dispatch_world_updates(updates);
                Some(runtime_id)
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "boss",
                    "practice_boss_spawn_failed",
                    &[
                        ("boss_id", runtime_id.to_string()),
                        ("map_id", expected_map.0.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                None
            }
        }
    }

    pub(crate) fn on_practice_boss_killed(
        &self,
        session_id: u64,
        canonical_boss_id: i32,
        previous_task: (i16, u8),
    ) -> Vec<Message> {
        let Some((boss_tier, npc_id)) = practice_tier_for_boss(canonical_boss_id) else {
            return Vec::new();
        };
        let active_practice = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .active_practices
            .remove(&session_id);

        // Always restore hidden NPC visibility when the training boss is defeated.
        let mut messages = vec![encode_hide_npc(npc_id, false)];

        let is_challenge = active_practice.is_some_and(|p| p.mode == PracticeMode::Challenge)
            || (boss_tier == 0 && previous_task == (10, 0));

        if is_challenge {
            let unlocked = {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                if let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) {
                    let cur = active.practice().progress;
                    if cur == boss_tier && cur < PracticeState::MAX_PROGRESS {
                        let next = cur.saturating_add(1);
                        active.practice_mut().progress = next;
                        active.mark_dirty();
                        Some(next)
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(new_progress) = unlocked {
                messages.extend(Self::notice(&next_tier_unlock_message(new_progress)));
            }
        } else if active_practice.is_some_and(|p| p.mode == PracticeMode::Practice) {
            messages.extend(Self::notice("Luyện tập hoàn thành!"));
        }

        messages
    }

    pub(crate) fn tick_active_practices(&self, now_ms: u64) {
        let due_sessions: Vec<(u64, ActivePracticeSession)> = {
            let scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            scheduled
                .active_practices
                .iter()
                .filter(|(_, p)| {
                    p.mode == PracticeMode::Practice
                        && now_ms.saturating_sub(p.last_tick_ms) >= PRACTICE_TICK_INTERVAL_MS
                })
                .map(|(&sid, &p)| (sid, p))
                .collect()
        };

        for (session_id, practice) in due_sessions {
            let still_valid = self.with_active_player(session_id, |player| {
                player.map_id == practice.map_id && player.hp > 0
            });
            if still_valid != Some(true) {
                self.scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned")
                    .active_practices
                    .remove(&session_id);
                if self.with_active_player(session_id, |p| p.map_id == practice.map_id)
                    == Some(true)
                {
                    self.send_reliable_to_session(session_id, vec![encode_hide_npc(practice.npc_id, false)]);
                }
                continue;
            }

            let gain = PracticeState::rate_for_tier(practice.tier);
            let granted = {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                if let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) {
                    active.power = active.power.saturating_add(gain);
                    active.potential = active.potential.saturating_add(gain);
                    active.mark_dirty();
                    true
                } else {
                    false
                }
            };
            if granted {
                if let Some(entry) = self
                    .scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned")
                    .active_practices
                    .get_mut(&session_id)
                {
                    entry.last_tick_ms = now_ms;
                }
                let mut msgs = vec![encode_power_potential_gain(gain)];
                msgs.extend(Self::notice(&format!(
                    "Luyện tập nhận +{gain} sức mạnh và +{gain} tiềm năng!"
                )));
                self.send_reliable_to_session(session_id, msgs);
            }
        }
    }

    fn send_reliable_to_session(&self, session_id: u64, messages: Vec<Message>) {
        if messages.is_empty() {
            return;
        }
        let sender = self
            .outbound
            .read()
            .expect("outbound registry poisoned")
            .get(&session_id)
            .cloned();
        if let Some(sender) = sender {
            let _ = sender.send_all_reliable(messages);
        }
    }

    // -------------------------------------------------------------------------
    // Working Vòng quay May mắn (cmd -127 & Thượng Đế NPC 19)
    // -------------------------------------------------------------------------

    fn open_lucky_spin_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let spins = player.practice().lucky_spin_count;
        let title = format!(
            "Vòng quay may mắn Thượng Đế (10.000.000 vàng / lượt)\nSố lượt đã quay: {spins} lượt"
        );
        self.open_menu_with_context(
            session,
            player.map_id,
            NpcTemplateId(THUONG_DE_NPC_ID),
            &title,
            &[
                "Quay 1 lượt\n(10tr vàng)",
                "Quay 10 lượt\n(100tr vàng)",
                "Top Vòng quay\nMay mắn",
                "Đóng",
            ],
            OpenNpcMenuContext::ThuongDe(ThuongDeMenu::LuckySpinMenu),
        )
    }

    pub(crate) fn handle_lucky_spin_request(
        &self,
        session: SessionContext,
        mode: u8,
        count: u8,
    ) -> Vec<Message> {
        if mode == 0 && count == 0 {
            let Some(player) = self.active_player(session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi quay vòng quay may mắn.");
            };
            return self.open_lucky_spin_menu(session, &player);
        }
        let spins = count.clamp(1, 10);
        self.handle_lucky_spin(session, spins)
    }

    pub(crate) fn handle_lucky_spin(
        &self,
        session: SessionContext,
        requested_spins: u8,
    ) -> Vec<Message> {
        // Weighted authentic NRO Lucky Spin reward templates (verified against live catalog).
        const LUCKY_REWARDS: &[(i16, i64, u32)] = &[
            (220, 1, 20), // Đá lục bảo
            (221, 1, 20), // Đá saphia
            (222, 1, 20), // Đá ruby
            (223, 1, 20), // Đá titan
            (224, 1, 20), // Đá thạch anh tím
            (441, 1, 12), // Sao pha lê
            (442, 1, 12),
            (443, 1, 12),
            (444, 1, 12),
            (445, 1, 12),
            (446, 1, 12),
            (447, 1, 12),
            (18, 1, 8),  // Ngọc rồng 5 sao
            (19, 1, 10), // Ngọc rồng 6 sao
            (20, 1, 12), // Ngọc rồng 7 sao
            (17, 1, 4),  // Ngọc rồng 4 sao
            (457, 1, 2), // Thỏi vàng (jackpot)
        ];

        let spins = requested_spins.clamp(1, 10);
        let catalog = self.catalog();
        let valid_pool: Vec<(ItemTemplateId, i16, i64, u32)> = LUCKY_REWARDS
            .iter()
            .filter_map(|&(id, qty, weight)| {
                let tpl = catalog.items.get(&ItemTemplateId(id))?;
                Some((tpl.id, tpl.icon_id, qty, weight))
            })
            .collect();
        if valid_pool.is_empty() {
            return Self::notice("Vòng quay may mắn hiện chưa có vật phẩm khả dụng.");
        }
        let total_weight: u32 = valid_pool.iter().map(|entry| entry.3).sum();
        let now_ms = unix_time_millis();

        let outcome: Result<(PlayerSnapshot, Vec<i16>, Vec<String>, u8), &'static str> = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi quay vòng quay may mắn.");
            };
            if active.gold < LUCKY_SPIN_GOLD_COST {
                Err("Không đủ 10.000.000 vàng để quay Vòng quay May mắn!")
            } else {
                let mut candidate = active.as_ref().clone();
                let mut rolled_icons = Vec::with_capacity(usize::from(spins));
                let mut rolled_names = Vec::with_capacity(usize::from(spins));
                let mut completed = 0_u8;

                for _ in 0..spins {
                    if candidate.gold < LUCKY_SPIN_GOLD_COST {
                        break;
                    }
                    let entropy = self.next_drop_entropy();
                    let mut roll = (entropy % u64::from(total_weight)) as u32;
                    let mut chosen = valid_pool[0];
                    for &entry in &valid_pool {
                        if roll < entry.3 {
                            chosen = entry;
                            break;
                        }
                        roll -= entry.3;
                    }
                    if insert_inventory_reward(
                        &catalog,
                        &mut candidate,
                        chosen.0,
                        chosen.2,
                        Vec::new(),
                        now_ms,
                    )
                    .is_err()
                    {
                        break;
                    }
                    candidate.gold -= LUCKY_SPIN_GOLD_COST;
                    candidate.practice_mut().lucky_spin_count =
                        candidate.practice().lucky_spin_count.saturating_add(1);
                    rolled_icons.push(chosen.1);
                    if let Some(tpl) = catalog.items.get(&chosen.0) {
                        rolled_names.push(tpl.name.clone());
                    }
                    completed = completed.saturating_add(1);
                }

                if completed == 0 {
                    Err("Hành trang đã đầy, hãy dọn bớt ô trống trước khi quay!")
                } else {
                    active.replace_dirty(candidate.clone());
                    Ok((candidate, rolled_icons, rolled_names, completed))
                }
            }
        };

        let (player, rolled_icons, rolled_names, completed) = match outcome {
            Ok(data) => data,
            Err(err) => return Self::notice(err),
        };

        let mut responses = Vec::new();
        responses.push(encode_lucky_spin_result(&rolled_icons));
        responses.push(encode_currency(&player, self.client_version(session.id)));
        match encode_item_bag_update(&catalog, &player) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "lucky_spin_bag", &err),
        }
        let summary = if rolled_names.len() == 1 {
            format!("Vòng quay may mắn: bạn nhận được {}!", rolled_names[0])
        } else {
            format!(
                "Vòng quay may mắn ({completed} lượt): bạn nhận được {} vật phẩm (tổng {} lượt quay).",
                rolled_names.len(),
                player.practice().lucky_spin_count
            )
        };
        responses.extend(Self::notice(&summary));
        responses
    }

    pub(crate) fn handle_lucky_spin_top(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let catalog = self.catalog();
        let client_ver = self.client_version(session.id);
        let mut ranked: Vec<PlayerSnapshot> = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .active_players()
                .into_iter()
                .cloned()
                .collect()
        };
        if !ranked.iter().any(|p| p.id == player.id) {
            ranked.push(player.clone());
        }
        ranked.sort_by(|a, b| {
            b.practice()
                .lucky_spin_count
                .cmp(&a.practice().lucky_spin_count)
                .then_with(|| b.power.cmp(&a.power))
        });
        ranked.truncate(20);

        let entries: Vec<TopEntry> = ranked
            .into_iter()
            .enumerate()
            .map(|(idx, p)| {
                let (body, leg) = equipped_player_parts(&catalog, &p);
                let spins = p.practice().lucky_spin_count;
                TopEntry {
                    rank: (idx + 1) as i32,
                    player_id: p.id.0 as i32,
                    head: p.head,
                    body,
                    leg,
                    name: p.name,
                    info1: format!("{spins} lượt quay"),
                    info2: format!("SM: {}", p.power),
                }
            })
            .collect();

        match encode_top_list("Top Vòng quay May mắn", &entries, client_ver) {
            Ok(msg) => vec![msg],
            Err(err) => Self::protocol_failure(session, "lucky_spin_top", &err),
        }
    }
}
