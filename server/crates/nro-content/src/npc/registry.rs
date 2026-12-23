use super::definitions::{MenuAction, MenuOption, NpcMenu};
use super::static_menus::{action_menu, osin_menu, transport_menu};
use crate::ContentError;
use nro_data::GameCatalog;
use nro_domain::{MapId, NpcTemplateId};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default)]
pub struct NpcMenuRegistry {
    npc_names: HashMap<NpcTemplateId, String>,
    map_ids: HashSet<MapId>,
    map_npcs: HashMap<MapId, HashSet<NpcTemplateId>>,
    menus: HashMap<(MapId, NpcTemplateId, u8), NpcMenu>,
}

impl NpcMenuRegistry {
    #[must_use]
    pub fn from_catalog(catalog: &GameCatalog) -> Self {
        let mut registry = Self {
            npc_names: catalog
                .npcs
                .iter()
                .map(|(id, template)| (*id, template.name.clone()))
                .collect(),
            map_ids: catalog.maps.keys().copied().collect(),
            map_npcs: catalog
                .maps
                .iter()
                .map(|(map_id, map)| (*map_id, map.npc_ids.iter().copied().collect()))
                .collect(),
            menus: HashMap::new(),
        };
        registry.register_legacy_transport_menus();
        registry.register_catalog_shop_and_default_menus(catalog);
        registry
    }

    #[must_use]
    pub fn npc_count(&self) -> usize {
        self.npc_names.len()
    }

    #[must_use]
    pub fn menu_count(&self) -> usize {
        self.menus.len()
    }

    pub fn register(&mut self, menu: NpcMenu) -> Result<(), ContentError> {
        if !self.npc_names.contains_key(&menu.npc_id) {
            return Err(ContentError::MissingDefinition);
        }
        if !self
            .map_npcs
            .get(&menu.map_id)
            .is_some_and(|npcs| npcs.contains(&menu.npc_id))
        {
            return Err(ContentError::MissingDefinition);
        }
        if menu.title.trim().is_empty()
            || menu.options.is_empty()
            || menu
                .options
                .iter()
                .any(|option| option.label.trim().is_empty())
        {
            return Err(ContentError::InvalidConfiguration(
                "NPC menu needs a title and non-empty options",
            ));
        }
        if menu.options.iter().any(|option| {
            matches!(option.action, MenuAction::ChangeMap(map_id) if !self.map_ids.contains(&map_id))
        }) {
            return Err(ContentError::MissingDefinition);
        }
        let key = (menu.map_id, menu.npc_id, menu.context_id);
        if self.menus.contains_key(&key) {
            return Err(ContentError::DuplicateDefinition);
        }
        self.menus.insert(key, menu);
        Ok(())
    }

    #[must_use]
    pub fn resolve(
        &self,
        map_id: MapId,
        npc_id: NpcTemplateId,
        context_variant: u8,
    ) -> Option<&NpcMenu> {
        self.menus
            .get(&(map_id, npc_id, context_variant))
            .or_else(|| {
                (context_variant != 0)
                    .then(|| self.menus.get(&(map_id, npc_id, 0)))
                    .flatten()
            })
    }

    pub fn select(
        &self,
        map_id: MapId,
        npc_id: NpcTemplateId,
        context_id: u8,
        option: usize,
    ) -> Result<&MenuAction, ContentError> {
        self.menus
            .get(&(map_id, npc_id, context_id))
            .ok_or(ContentError::MissingDefinition)?
            .options
            .get(option)
            .map(|option| &option.action)
            .ok_or(ContentError::InvalidSelection)
    }

    #[allow(clippy::too_many_lines)]
    fn register_legacy_transport_menus(&mut self) {
        let mut menus = vec![
            transport_menu(
                24,
                10,
                0,
                &[("Đến Namec", 25), ("Đến Xayda", 26), ("Đến siêu thị", 84)],
            ),
            transport_menu(
                25,
                11,
                0,
                &[
                    ("Đến Trái Đất", 24),
                    ("Đến Xayda", 26),
                    ("Đến siêu thị", 84),
                ],
            ),
            transport_menu(
                26,
                12,
                0,
                &[
                    ("Đến Trái Đất", 24),
                    ("Đến Namec", 25),
                    ("Đến siêu thị", 84),
                ],
            ),
            transport_menu(84, 10, 0, &[("Về Trái Đất", 24)]),
            transport_menu(84, 10, 1, &[("Về Namec", 25)]),
            transport_menu(84, 10, 2, &[("Về Xayda", 26)]),
            osin_menu(
                50,
                vec![
                    ("Đến hành tinh Kaio", MenuAction::ChangeMap(MapId(48))),
                    ("Đến hành tinh Beerus", MenuAction::ChangeMap(MapId(154))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            osin_menu(
                154,
                vec![
                    ("Cửa hàng", MenuAction::OpenShop(32)),
                    (
                        "Đến hành tinh ngục tù",
                        MenuAction::Custom("osin_prison".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            osin_menu(
                155,
                vec![
                    ("Quay về", MenuAction::ChangeMap(MapId(154))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                0,
                67,
                "Thượng Đế vừa phát hiện Destron Gas đang hủy diệt sự sống trên Trái Đất.",
                vec![
                    (
                        "Thông tin\nchi tiết",
                        MenuAction::Custom("destron_gas_info".to_owned()),
                    ),
                    (
                        "100 bang hội\nhàng đầu",
                        MenuAction::Custom("clan_dungeon_rank_dependency".to_owned()),
                    ),
                    (
                        "Thành tích\nBang",
                        MenuAction::Custom("clan_dungeon_rank_dependency".to_owned()),
                    ),
                    ("Tham gia", MenuAction::Custom("join_khi_gas".to_owned())),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                5,
                54,
                "Trò chơi nhỏ",
                vec![
                    (
                        "Kéo\nBúa\nBao",
                        MenuAction::OpenMinigame("Kéo Búa Bao".to_owned()),
                    ),
                    (
                        "Con số\nmay mắn\nvàng",
                        MenuAction::OpenMinigame("Con số may mắn vàng".to_owned()),
                    ),
                    (
                        "Con số\nmay mắn\nngọc xanh",
                        MenuAction::OpenMinigame("Con số may mắn ngọc xanh".to_owned()),
                    ),
                    (
                        "Chọn ai đây",
                        MenuAction::OpenMinigame("Chọn ai đây".to_owned()),
                    ),
                    ("Đóng", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                43,
                42,
                "Con muốn nâng giới hạn sức mạnh cho bản thân hay đệ tử?",
                vec![
                    (
                        "Bản thân\n500tr vàng",
                        MenuAction::Custom("power_limit_self".to_owned()),
                    ),
                    (
                        "Đệ tử\n500tr vàng",
                        MenuAction::Custom("power_limit_pet".to_owned()),
                    ),
                    ("Chuyển\nsinh", MenuAction::Custom("rebirth".to_owned())),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                46,
                18,
                "Ta có thể giúp con luyện tập hoặc nhận phần thưởng Siêu Thần Thủy.",
                vec![
                    (
                        "Tập luyện",
                        MenuAction::Custom("training_dependency".to_owned()),
                    ),
                    (
                        "Siêu\nThần Thủy",
                        MenuAction::Custom("super_divine_water_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                47,
                17,
                "Cần cù bù siêng năng. Ngươi muốn nhận việc gì?",
                vec![
                    (
                        "Nhiệm vụ\nhàng ngày",
                        MenuAction::Custom("side_task_dependency".to_owned()),
                    ),
                    (
                        "Nhiệm vụ\nthành tích",
                        MenuAction::Custom("achievement_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                84,
                17,
                "Cần cù bù siêng năng. Ngươi muốn nhận việc gì?",
                vec![
                    (
                        "Nhiệm vụ\nhàng ngày",
                        MenuAction::Custom("side_task_dependency".to_owned()),
                    ),
                    (
                        "Nhiệm vụ\nthành tích",
                        MenuAction::Custom("achievement_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                50,
                43,
                "Tập luyện với Tổ sư Kaio sẽ tăng sức mạnh mỗi phút.",
                vec![
                    (
                        "Đăng ký\ntập tự động",
                        MenuAction::Custom("training_dependency".to_owned()),
                    ),
                    (
                        "Đồng ý\nluyện tập",
                        MenuAction::Custom("training_dependency".to_owned()),
                    ),
                    ("Không\nđồng ý", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                116,
                43,
                "Tập luyện với Tổ sư Kaio sẽ tăng sức mạnh mỗi phút.",
                vec![
                    (
                        "Đăng ký\ntập tự động",
                        MenuAction::Custom("training_dependency".to_owned()),
                    ),
                    (
                        "Đồng ý\nluyện tập",
                        MenuAction::Custom("training_dependency".to_owned()),
                    ),
                    ("Không\nđồng ý", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                0,
                77,
                "Đang diễn ra sự kiện đua hạng mùa 1.",
                vec![
                    (
                        "Đua hạng\nSức mạnh",
                        MenuAction::Custom("top_power_dependency".to_owned()),
                    ),
                    (
                        "Đua hạng\nNạp",
                        MenuAction::Custom("top_recharge_dependency".to_owned()),
                    ),
                    (
                        "Xếp hạng\nNhiệm Vụ",
                        MenuAction::Custom("top_task_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                7,
                77,
                "Đang diễn ra sự kiện đua hạng mùa 1.",
                vec![
                    (
                        "Đua hạng\nSức mạnh",
                        MenuAction::Custom("top_power_dependency".to_owned()),
                    ),
                    (
                        "Đua hạng\nNạp",
                        MenuAction::Custom("top_recharge_dependency".to_owned()),
                    ),
                    (
                        "Xếp hạng\nNhiệm Vụ",
                        MenuAction::Custom("top_task_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                14,
                77,
                "Đang diễn ra sự kiện đua hạng mùa 1.",
                vec![
                    (
                        "Đua hạng\nSức mạnh",
                        MenuAction::Custom("top_power_dependency".to_owned()),
                    ),
                    (
                        "Đua hạng\nNạp",
                        MenuAction::Custom("top_recharge_dependency".to_owned()),
                    ),
                    (
                        "Xếp hạng\nNhiệm Vụ",
                        MenuAction::Custom("top_task_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                0,
                39,
                "Xin chào, ta có một số vật phẩm đặc biệt cậu có muốn xem không?",
                vec![
                    ("Cửa hàng", MenuAction::OpenShop(9)),
                    (
                        "Mua lại\nvật phẩm",
                        MenuAction::Custom("buyback_dependency".to_owned()),
                    ),
                    ("Tiệm\nhớt tóc", MenuAction::OpenShop(5)),
                    ("Quà\nđiểm danh", MenuAction::OpenShop(35)),
                    (
                        "Điểm danh",
                        MenuAction::Custom("daily_checkin_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                5,
                39,
                "Xin chào, ta có một số vật phẩm đặc biệt cậu có muốn xem không?",
                vec![
                    ("Cửa hàng", MenuAction::OpenShop(9)),
                    (
                        "Mua lại\nvật phẩm",
                        MenuAction::Custom("buyback_dependency".to_owned()),
                    ),
                    ("Tiệm\nhớt tóc", MenuAction::OpenShop(5)),
                    ("Quà\nđiểm danh", MenuAction::OpenShop(35)),
                    (
                        "Điểm danh",
                        MenuAction::Custom("daily_checkin_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                7,
                39,
                "Xin chào, ta có một số vật phẩm đặc biệt cậu có muốn xem không?",
                vec![
                    ("Cửa hàng", MenuAction::OpenShop(9)),
                    (
                        "Mua lại\nvật phẩm",
                        MenuAction::Custom("buyback_dependency".to_owned()),
                    ),
                    ("Tiệm\nhớt tóc", MenuAction::OpenShop(5)),
                    ("Quà\nđiểm danh", MenuAction::OpenShop(35)),
                    (
                        "Điểm danh",
                        MenuAction::Custom("daily_checkin_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                13,
                39,
                "Xin chào, ta có một số vật phẩm đặc biệt cậu có muốn xem không?",
                vec![
                    ("Cửa hàng", MenuAction::OpenShop(9)),
                    (
                        "Mua lại\nvật phẩm",
                        MenuAction::Custom("buyback_dependency".to_owned()),
                    ),
                    ("Tiệm\nhớt tóc", MenuAction::OpenShop(5)),
                    ("Quà\nđiểm danh", MenuAction::OpenShop(35)),
                    (
                        "Điểm danh",
                        MenuAction::Custom("daily_checkin_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                14,
                39,
                "Xin chào, ta có một số vật phẩm đặc biệt cậu có muốn xem không?",
                vec![
                    ("Cửa hàng", MenuAction::OpenShop(9)),
                    (
                        "Mua lại\nvật phẩm",
                        MenuAction::Custom("buyback_dependency".to_owned()),
                    ),
                    ("Tiệm\nhớt tóc", MenuAction::OpenShop(5)),
                    ("Quà\nđiểm danh", MenuAction::OpenShop(35)),
                    (
                        "Điểm danh",
                        MenuAction::Custom("daily_checkin_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                20,
                39,
                "Xin chào, ta có một số vật phẩm đặc biệt cậu có muốn xem không?",
                vec![
                    ("Cửa hàng", MenuAction::OpenShop(9)),
                    (
                        "Mua lại\nvật phẩm",
                        MenuAction::Custom("buyback_dependency".to_owned()),
                    ),
                    ("Tiệm\nhớt tóc", MenuAction::OpenShop(5)),
                    ("Quà\nđiểm danh", MenuAction::OpenShop(35)),
                    (
                        "Điểm danh",
                        MenuAction::Custom("daily_checkin_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                102,
                37,
                "Cám ơn bạn đã đến đây giúp chúng tôi.",
                vec![
                    ("Kể chuyện", MenuAction::Custom("calick_story".to_owned())),
                    ("Cửa hàng", MenuAction::OpenShop(10)),
                ],
            ),
            action_menu(
                5,
                74,
                "Ta chỉ bán đồ cho người giàu. Ngươi muốn xem cửa hàng nào?",
                vec![
                    (
                        "CỬA HÀNG NGỌC XANH",
                        MenuAction::Custom("fide_accessory_shop".to_owned()),
                    ),
                    (
                        "CỬA HÀNG NÂNG CẤP",
                        MenuAction::Custom("fide_upgrade_shop".to_owned()),
                    ),
                    ("CỬA HÀNG\nCAO CẤP", MenuAction::OpenShop(23)),
                    (
                        "CỬA HÀNG QUY ĐỔI",
                        MenuAction::Custom("fide_boss_shop".to_owned()),
                    ),
                    (
                        "CỬA HÀNG\nĐỆ TỬ",
                        MenuAction::Custom("fide_pet_shop_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                153,
                74,
                "Hãy mang ngọc rồng về cho ta.",
                vec![
                    (
                        "Đưa ngọc",
                        MenuAction::Custom("namek_ball_war_dependency".to_owned()),
                    ),
                    ("Đóng", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                24,
                29,
                "Đường đến với ngọc rồng sao đen cần trạng thái đại chiến đang hoạt động.",
                vec![
                    (
                        "Hướng dẫn\nthêm",
                        MenuAction::Custom("black_ball_info".to_owned()),
                    ),
                    (
                        "Tham gia /\nNhận thưởng",
                        MenuAction::Custom("black_ball_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                25,
                29,
                "Đường đến với ngọc rồng sao đen cần trạng thái đại chiến đang hoạt động.",
                vec![
                    (
                        "Hướng dẫn\nthêm",
                        MenuAction::Custom("black_ball_info".to_owned()),
                    ),
                    (
                        "Tham gia /\nNhận thưởng",
                        MenuAction::Custom("black_ball_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                26,
                29,
                "Đường đến với ngọc rồng sao đen cần trạng thái đại chiến đang hoạt động.",
                vec![
                    (
                        "Hướng dẫn\nthêm",
                        MenuAction::Custom("black_ball_info".to_owned()),
                    ),
                    (
                        "Tham gia /\nNhận thưởng",
                        MenuAction::Custom("black_ball_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                52,
                23,
                "Đại hội võ thuật đang chờ những chiến binh mạnh nhất.",
                vec![
                    (
                        "Thông tin",
                        MenuAction::Custom("martial_tournament_dependency".to_owned()),
                    ),
                    (
                        "Đăng ký",
                        MenuAction::Custom("martial_tournament_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                129,
                23,
                "Đại hội võ thuật lần thứ 23 diễn ra bất kể ngày đêm.",
                vec![
                    (
                        "Hướng dẫn\nthêm",
                        MenuAction::Custom("martial_tournament_23_dependency".to_owned()),
                    ),
                    (
                        "Thi đấu",
                        MenuAction::Custom("martial_tournament_23_dependency".to_owned()),
                    ),
                    (
                        "Nhận thưởng",
                        MenuAction::Custom("martial_tournament_23_dependency".to_owned()),
                    ),
                    ("Về\nĐại Hội", MenuAction::ChangeMap(MapId(52))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                57,
                26,
                "Trại Độc Nhãn chỉ cập nhật khi phụ bản bang hội đang chạy.",
                vec![(
                    "Kiểm tra\nphụ bản",
                    MenuAction::Custom("join_doanh_trai".to_owned()),
                )],
            ),
            action_menu(
                113,
                22,
                "Đại hội võ thuật Siêu Hạng diễn ra 24/7.",
                vec![
                    (
                        "100 cao thủ\nhàng đầu",
                        MenuAction::Custom("super_rank_dependency".to_owned()),
                    ),
                    (
                        "Hướng dẫn\nthêm",
                        MenuAction::Custom("super_rank_dependency".to_owned()),
                    ),
                    (
                        "Thi đấu",
                        MenuAction::Custom("super_rank_dependency".to_owned()),
                    ),
                    (
                        "Ưu tiên\nđấu ngay",
                        MenuAction::Custom("super_rank_dependency".to_owned()),
                    ),
                    ("Về\nĐại Hội", MenuAction::ChangeMap(MapId(52))),
                ],
            ),
            action_menu(
                140,
                62,
                "Hãy giúp ta đánh bại bản sao do Commeson tạo ra.",
                vec![
                    (
                        "Hướng dẫn\nthêm",
                        MenuAction::Custom("commeson_info".to_owned()),
                    ),
                    (
                        "Khiêu chiến",
                        MenuAction::Custom("commeson_clone_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                153,
                78,
                "Hãy mang ngọc rồng về cho ta.",
                vec![
                    (
                        "Đưa ngọc",
                        MenuAction::Custom("namek_ball_war_dependency".to_owned()),
                    ),
                    ("Đóng", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                154,
                56,
                "Thử đánh với ta xem nào. Ta có thể dạy ngươi tuyệt kỹ hoặc chế tạo trang bị.",
                vec![
                    (
                        "Chế tạo\nThiên Sứ",
                        MenuAction::Custom("angel_crafting_dependency".to_owned()),
                    ),
                    (
                        "Học\ntuyệt kỹ",
                        MenuAction::Custom("whis_special_skill".to_owned()),
                    ),
                    (
                        "100 người hàng đầu",
                        MenuAction::Custom("whis_rank_dependency".to_owned()),
                    ),
                    (
                        "Luyện tập",
                        MenuAction::Custom("training_dependency".to_owned()),
                    ),
                ],
            ),
            action_menu(
                166,
                72,
                "Cửa hàng chuyên kì trân dị bảo không ở đâu có được.",
                vec![(
                    "Cửa hàng",
                    MenuAction::Custom("tori_shop_dependency".to_owned()),
                )],
            ),
            action_menu(
                183,
                72,
                "Cửa hàng chuyên kì trân dị bảo không ở đâu có được.",
                vec![(
                    "Cửa hàng",
                    MenuAction::Custom("tori_shop_dependency".to_owned()),
                )],
            ),
            action_menu(
                24,
                63,
                "Gô Tên, Ca Lích và Monaka đang gặp chuyện ở hành tinh Potaufeu. Hãy đến đó ngay!",
                vec![
                    ("Đến\nPotaufeu", MenuAction::ChangeMap(MapId(139))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                139,
                63,
                "Tàu vũ trụ của ta có thể đưa cậu đến hành tinh khác chỉ trong 3 giây.",
                vec![
                    ("Đến\nTrái Đất", MenuAction::ChangeMap(MapId(24))),
                    ("Đến\nNamếc", MenuAction::ChangeMap(MapId(25))),
                    ("Đến\nXayda", MenuAction::ChangeMap(MapId(26))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                102,
                38,
                "Chào chú, cháu có thể giúp gì?",
                vec![
                    ("Kể\nChuyện", MenuAction::Custom("calick_story".to_owned())),
                    (
                        "Quay về\nQuá khứ",
                        MenuAction::Custom("calick_past".to_owned()),
                    ),
                ],
            ),
            action_menu(
                50,
                45,
                "Ta có thể giúp gì cho ngươi?",
                vec![
                    ("Đến\nKaio", MenuAction::ChangeMap(MapId(48))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                52,
                45,
                "Ta có thể giúp gì cho ngươi?",
                vec![("Từ chối", MenuAction::Custom("close".to_owned()))],
            ),
            action_menu(
                114,
                45,
                "Ta có thể giúp gì cho ngươi?",
                vec![
                    ("Về nhà", MenuAction::Custom("return_home".to_owned())),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                116,
                44,
                "Ta có thể giúp gì cho ngươi?",
                vec![("Từ chối", MenuAction::Custom("close".to_owned()))],
            ),
            action_menu(
                116,
                45,
                "Kibit hiện chưa có chức năng tại Thánh địa Kaio.",
                vec![("Đóng", MenuAction::Custom("close".to_owned()))],
            ),
            action_menu(
                78,
                19,
                "Thượng Đế hiện chưa có chức năng tại Lãnh địa Fize.",
                vec![("Đóng", MenuAction::Custom("close".to_owned()))],
            ),
            action_menu(
                78,
                20,
                "Thần Vũ Trụ hiện chưa có chức năng tại Lãnh địa Fize.",
                vec![("Đóng", MenuAction::Custom("close".to_owned()))],
            ),
            action_menu(
                78,
                64,
                "Ta có thể giúp gì cho ngươi?",
                vec![("Từ chối", MenuAction::Custom("close".to_owned()))],
            ),
            action_menu(
                145,
                64,
                "Ta có thể giúp gì cho ngươi?",
                vec![("Từ chối", MenuAction::Custom("close".to_owned()))],
            ),
            action_menu(
                160,
                71,
                "Ta có thể giúp gì cho ngươi?",
                vec![("Từ chối", MenuAction::Custom("close".to_owned()))],
            ),
            action_menu(
                80,
                60,
                "Hành tinh này sắp nổ tung rồi, mau rời khỏi đây!",
                vec![("Chuẩn", MenuAction::ChangeMap(MapId(131)))],
            ),
            action_menu(
                131,
                60,
                "Đây là đâu?",
                vec![
                    ("Bó tay", MenuAction::Custom("close".to_owned())),
                    ("Về chỗ cũ", MenuAction::ChangeMap(MapId(80))),
                ],
            ),
            action_menu(
                45,
                19,
                "Con cần ta giúp việc gì?",
                vec![
                    (
                        "Tập luyện",
                        MenuAction::Custom("training_dependency".to_owned()),
                    ),
                    ("Đến\nKaio", MenuAction::ChangeMap(MapId(48))),
                    (
                        "Quay ngọc\nmay mắn",
                        MenuAction::Custom("lucky_round_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                141,
                19,
                "Hãy nắm lấy tay ta mau!",
                vec![
                    (
                        "Về\nthần điện",
                        MenuAction::Custom("snake_way_return_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                48,
                20,
                "Ta sẽ đưa con đi.",
                vec![
                    (
                        "Tập luyện",
                        MenuAction::Custom("training_dependency".to_owned()),
                    ),
                    ("Về\nthần điện", MenuAction::ChangeMap(MapId(45))),
                    ("Thánh địa\nKaio", MenuAction::ChangeMap(MapId(50))),
                    (
                        "Con đường\nrắn độc",
                        MenuAction::Custom("snake_way_dependency".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                133,
                61,
                "Hãy cố gắng luyện tập\nThu thập 9.999 bí kíp để đổi trang phục Yardrat nhé!",
                vec![
                    (
                        "Nhận\nthưởng",
                        MenuAction::Custom("goku_ssj2_yardrat".to_owned()),
                    ),
                    ("Đồng ý", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                0,
                49,
                "A mi phò phò, thí chủ hãy giúp giải cứu đồ đệ của bần tăng đang bị phong ấn tại Ngũ Hành Sơn.",
                vec![
                    ("Đồng ý", MenuAction::ChangeMap(MapId(123))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                123,
                49,
                "Ra khỏi ngôi làng này sẽ gặp ngọn núi Ngũ Hành Sơn.",
                vec![
                    ("Về\nLàng Aru", MenuAction::ChangeMap(MapId(0))),
                    ("Đóng", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                122,
                49,
                "A mi phò phò, thí chủ hãy thu thập đủ 10 cái mỗi chữ Khai, Giải, Ấn, Phong.",
                vec![
                    (
                        "Giải\nphong ấn",
                        MenuAction::Custom("duong_tang_unseal".to_owned()),
                    ),
                    ("Về\nLàng Aru", MenuAction::ChangeMap(MapId(0))),
                ],
            ),
            action_menu(
                154,
                55,
                "...",
                vec![
                    ("Về\nthánh địa\nKaio", MenuAction::ChangeMap(MapId(50))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                19,
                12,
                "Đội quân của Fide đang ở Thung lũng Nappa, ta sẽ đưa ngươi đến đó.",
                vec![
                    ("Đến Cold", MenuAction::ChangeMap(MapId(109))),
                    ("Đến\nNappa", MenuAction::ChangeMap(MapId(68))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            action_menu(
                19,
                12,
                "Đội quân của Fide đang ở Thung lũng Nappa, ta sẽ đưa ngươi đến chỗ Kuku.",
                vec![
                    (
                        "Đến chỗ\nKuku",
                        MenuAction::Custom("cui_boss_finder_dependency".to_owned()),
                    ),
                    ("Đến Cold", MenuAction::ChangeMap(MapId(109))),
                    ("Đến\nNappa", MenuAction::ChangeMap(MapId(68))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            )
            .with_context(3),
            action_menu(
                19,
                12,
                "Đội quân của Fide đang ở Thung lũng Nappa, ta sẽ đưa ngươi đến chỗ Mập đầu đinh.",
                vec![
                    (
                        "Đến chỗ\nMập đầu đinh",
                        MenuAction::Custom("cui_boss_finder_dependency".to_owned()),
                    ),
                    ("Đến Cold", MenuAction::ChangeMap(MapId(109))),
                    ("Đến\nNappa", MenuAction::ChangeMap(MapId(68))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            )
            .with_context(4),
            action_menu(
                19,
                12,
                "Đội quân của Fide đang ở Thung lũng Nappa, ta sẽ đưa ngươi đến chỗ Rambo.",
                vec![
                    (
                        "Đến chỗ\nRambo",
                        MenuAction::Custom("cui_boss_finder_dependency".to_owned()),
                    ),
                    ("Đến Cold", MenuAction::ChangeMap(MapId(109))),
                    ("Đến\nNappa", MenuAction::ChangeMap(MapId(68))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            )
            .with_context(5),
            action_menu(
                68,
                12,
                "Ngươi muốn về Thành phố Vegeta?",
                vec![
                    ("Đồng ý", MenuAction::ChangeMap(MapId(19))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
        ];
        menus.push(action_menu(
            52,
            44,
            "Mabư đã thoát khỏi vỏ bọc. Hãy cùng ta ngăn chặn hắn.",
            vec![
                (
                    "Tham gia",
                    MenuAction::Custom("mabu_event_dependency".to_owned()),
                ),
                ("Từ chối", MenuAction::Custom("close".to_owned())),
            ],
        ));
        menus.push(action_menu(
            127,
            44,
            "Ta có thể phù hộ ngươi bằng sức mạnh của Thần Kaiô trong chiến trường Mabư.",
            vec![
                (
                    "Phù hộ",
                    MenuAction::Custom("mabu_event_dependency".to_owned()),
                ),
                ("Về\nĐại Hội", MenuAction::ChangeMap(MapId(52))),
                ("Từ chối", MenuAction::Custom("close".to_owned())),
            ],
        ));
        for map_id in [114, 115, 117, 118, 119, 120] {
            menus.push(action_menu(
                map_id,
                44,
                "Phép thuật Mabư chỉ có thể giải theo điểm tích lũy của phụ bản đang chạy.",
                vec![
                    (
                        "Hướng dẫn\nthêm",
                        MenuAction::Custom("mabu_event_dependency".to_owned()),
                    ),
                    (
                        "Giải trừ\nphép thuật",
                        MenuAction::Custom("mabu_event_dependency".to_owned()),
                    ),
                    (
                        "Xuống\ntầng dưới",
                        MenuAction::Custom("mabu_event_dependency".to_owned()),
                    ),
                ],
            ));
            menus.push(action_menu(
                map_id,
                46,
                "Bọn Kaiô đã có mặt tại đây. Hãy chuẩn bị tiếp khách!",
                vec![
                    (
                        "Hướng dẫn\nthêm",
                        MenuAction::Custom("mabu_event_dependency".to_owned()),
                    ),
                    (
                        "Giải trừ /\nXuống tầng",
                        MenuAction::Custom("mabu_event_dependency".to_owned()),
                    ),
                    ("Về nhà", MenuAction::Custom("return_home".to_owned())),
                ],
            ));
        }
        for (&map_id, npcs) in &self.map_npcs {
            if map_id != MapId(102) && npcs.contains(&NpcTemplateId(38)) {
                menus.push(action_menu(
                    map_id.0,
                    38,
                    "Chào chú, cháu có thể giúp gì?",
                    vec![
                        ("Kể\nChuyện", MenuAction::Custom("calick_story".to_owned())),
                        (
                            "Đi đến\nTương lai",
                            MenuAction::Custom("calick_future".to_owned()),
                        ),
                        ("Từ chối", MenuAction::Custom("close".to_owned())),
                    ],
                ));
            }
        }
        for menu in menus {
            if self.can_register(&menu) {
                self.register(menu)
                    .expect("built-in NPC transport menu must be valid");
            }
        }
    }

    fn can_register(&self, menu: &NpcMenu) -> bool {
        self.npc_names.contains_key(&menu.npc_id)
            && self
                .map_npcs
                .get(&menu.map_id)
                .is_some_and(|npcs| npcs.contains(&menu.npc_id))
            && menu.options.iter().all(|option| match option.action {
                MenuAction::ChangeMap(map_id) => self.map_ids.contains(&map_id),
                _ => true,
            })
    }

    fn register_catalog_shop_and_default_menus(&mut self, catalog: &GameCatalog) {
        let mut npc_shops: HashMap<NpcTemplateId, Vec<i16>> = HashMap::new();
        for shop in catalog.shops.values() {
            npc_shops.entry(shop.npc_id).or_default().push(shop.id);
        }

        for (map_id, map) in &catalog.maps {
            for &npc_id in &map.npc_ids {
                if matches!(npc_id.0, 10 | 11 | 12 | 21 | 44 | 66) {
                    continue;
                }
                let Some(shop_ids) = npc_shops.get(&npc_id) else {
                    continue;
                };
                let key = (*map_id, npc_id, 0);
                if self.menus.contains_key(&key) {
                    continue;
                }
                let npc_name = catalog
                    .npcs
                    .get(&npc_id)
                    .map_or("NPC", |npc| npc.name.as_str());

                let mut options = Vec::new();
                for &shop_id in shop_ids {
                    let shop_tag = catalog
                        .shops
                        .get(&shop_id)
                        .map_or("Cửa hàng", |s| s.tag_name.as_str());
                    let label = shop_tag_to_label(shop_tag);
                    options.push(MenuOption {
                        label,
                        action: MenuAction::OpenShop(shop_id),
                    });
                }
                options.push(MenuOption {
                    label: "Từ chối".to_owned(),
                    action: MenuAction::Custom("close".to_owned()),
                });

                let menu = NpcMenu {
                    map_id: *map_id,
                    npc_id,
                    context_id: 0,
                    title: format!("{npc_name} xin chào! Bạn cần mua gì?"),
                    options,
                };
                let _ = self.register(menu);
            }
        }
    }
}

fn shop_tag_to_label(tag_name: &str) -> String {
    match tag_name {
        "SANTA" => "Cửa hàng".to_string(),
        "SANTA_HEAD" => "Tiệm hớt tóc".to_string(),
        "SANTA_PHUKIEN" | "SANTA_PHU_KIEN" | "SANTA_PHUKIN" => "Cửa hàng đặc biệt".to_string(),
        "DIEM_DANH" => "Điểm danh".to_string(),
        "BUA_1H" => "Bùa 1 giờ".to_string(),
        "BUA_8H" => "Bùa 8 giờ".to_string(),
        "BUA_1M" => "Bùa 1 tháng".to_string(),
        "SHOP_DIEMSANBOSS" => "Cửa hàng Săn Boss".to_string(),
        "SHOP_NANGCAP" => "Cửa hàng Nâng cấp".to_string(),
        "SHOP_XU_KRAI" => "Cửa hàng Xu Krai".to_string(),
        "SHOP_XU_CHILL" => "Cửa hàng Xu Chill".to_string(),
        "SHOP_VND" => "Cửa hàng VND".to_string(),
        "BARDOCK_SHOP" => "Cửa hàng Bardock".to_string(),
        "SHOP_NHS" => "Cửa hàng Ngũ Hành Sơn".to_string(),
        "SHOP_QUY_LAO" => "Cửa hàng Quy Lão".to_string(),
        "BUNMA_PHU_KIEN" => "Cửa hàng phụ kiện".to_string(),
        "BUNMA_COOLER" => "Máy dò Capsule cấp 2".to_string(),
        "BUNMA" | "DENDE" | "APPULE" | "URON" | "BUNMA_FUTURE" | "BILL" | "OSIN" | "TRUONG_LAO" => {
            "Cửa hàng".to_string()
        }
        other => {
            let clean = other
                .strip_prefix("SHOP_")
                .or_else(|| other.strip_prefix("SANTA_"))
                .unwrap_or(other)
                .replace('_', " ");
            format!("Cửa hàng {clean}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn registry() -> NpcMenuRegistry {
        let catalog = GameCatalog::from_nosql_dir(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        NpcMenuRegistry::from_catalog(&catalog)
    }

    #[test]
    fn vietnamese_osin_menus_preserve_shop_and_transport_actions() {
        let registry = registry();
        for (map_id, expected) in [
            (
                50,
                vec![
                    ("Đến hành tinh Kaio", MenuAction::ChangeMap(MapId(48))),
                    ("Đến hành tinh Beerus", MenuAction::ChangeMap(MapId(154))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            (
                154,
                vec![
                    ("Cửa hàng", MenuAction::OpenShop(32)),
                    (
                        "Đến hành tinh ngục tù",
                        MenuAction::Custom("osin_prison".to_owned()),
                    ),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
            (
                155,
                vec![
                    ("Quay về", MenuAction::ChangeMap(MapId(154))),
                    ("Từ chối", MenuAction::Custom("close".to_owned())),
                ],
            ),
        ] {
            let menu = registry
                .resolve(MapId(map_id), NpcTemplateId(44), 0)
                .unwrap();
            assert_eq!(menu.options.len(), expected.len());
            for (option, (label, action)) in menu.options.iter().zip(expected) {
                assert_eq!(option.label, label);
                assert_eq!(option.action, action);
            }
        }
    }

    #[test]
    fn vietnamese_shop_labels_do_not_change_lookup_tags() {
        for (tag, expected) in [
            ("SANTA_PHUKIEN", "Cửa hàng đặc biệt"),
            ("SHOP_DIEMSANBOSS", "Cửa hàng Săn Boss"),
            ("SHOP_XU_KRAI", "Cửa hàng Xu Krai"),
            ("BARDOCK_SHOP", "Cửa hàng Bardock"),
            ("SHOP_CUSTOM", "Cửa hàng CUSTOM"),
            ("SANTA_CUSTOM", "Cửa hàng CUSTOM"),
        ] {
            assert_eq!(shop_tag_to_label(tag), expected);
        }
    }

    #[test]
    fn planet_transport_menus_use_vietnamese_labels_and_preserve_destinations() {
        let registry = registry();
        let cases = [
            (
                24,
                10,
                0,
                vec![("Đến Namec", 25), ("Đến Xayda", 26), ("Đến siêu thị", 84)],
            ),
            (
                25,
                11,
                0,
                vec![
                    ("Đến Trái Đất", 24),
                    ("Đến Xayda", 26),
                    ("Đến siêu thị", 84),
                ],
            ),
            (
                26,
                12,
                0,
                vec![
                    ("Đến Trái Đất", 24),
                    ("Đến Namec", 25),
                    ("Đến siêu thị", 84),
                ],
            ),
            (84, 10, 0, vec![("Về Trái Đất", 24)]),
            (84, 10, 1, vec![("Về Namec", 25)]),
            (84, 10, 2, vec![("Về Xayda", 26)]),
        ];

        for (map_id, npc_id, context, expected) in cases {
            let menu = registry
                .resolve(MapId(map_id), NpcTemplateId(npc_id), context)
                .unwrap();
            assert_eq!(menu.options.len(), expected.len());
            for (option, (label, destination)) in menu.options.iter().zip(expected) {
                assert_eq!(option.label, label);
                assert_eq!(option.action, MenuAction::ChangeMap(MapId(destination)));
            }
        }
    }

    #[test]
    fn migrated_travel_and_reward_routes_are_registered() {
        let registry = registry();
        let cases = [
            (
                MapId(24),
                NpcTemplateId(63),
                0,
                MenuAction::ChangeMap(MapId(139)),
            ),
            (
                MapId(50),
                NpcTemplateId(45),
                0,
                MenuAction::ChangeMap(MapId(48)),
            ),
            (
                MapId(133),
                NpcTemplateId(61),
                0,
                MenuAction::Custom("goku_ssj2_yardrat".to_owned()),
            ),
            (
                MapId(0),
                NpcTemplateId(49),
                0,
                MenuAction::ChangeMap(MapId(123)),
            ),
            (
                MapId(122),
                NpcTemplateId(49),
                0,
                MenuAction::Custom("duong_tang_unseal".to_owned()),
            ),
            (
                MapId(154),
                NpcTemplateId(55),
                0,
                MenuAction::ChangeMap(MapId(50)),
            ),
            (
                MapId(19),
                NpcTemplateId(12),
                0,
                MenuAction::ChangeMap(MapId(109)),
            ),
            (
                MapId(68),
                NpcTemplateId(12),
                0,
                MenuAction::ChangeMap(MapId(19)),
            ),
            (
                MapId(0),
                NpcTemplateId(67),
                0,
                MenuAction::Custom("destron_gas_info".to_owned()),
            ),
            (
                MapId(43),
                NpcTemplateId(42),
                0,
                MenuAction::Custom("power_limit_self".to_owned()),
            ),
            (
                MapId(5),
                NpcTemplateId(74),
                0,
                MenuAction::Custom("fide_accessory_shop".to_owned()),
            ),
            (
                MapId(140),
                NpcTemplateId(62),
                0,
                MenuAction::Custom("commeson_info".to_owned()),
            ),
            (
                MapId(153),
                NpcTemplateId(74),
                0,
                MenuAction::Custom("namek_ball_war_dependency".to_owned()),
            ),
        ];

        for (map_id, npc_id, context, expected) in cases {
            assert_eq!(
                registry.select(map_id, npc_id, context, 0).unwrap(),
                &expected
            );
        }
        assert_eq!(
            registry.select(MapId(19), NpcTemplateId(12), 3, 0).unwrap(),
            &MenuAction::Custom("cui_boss_finder_dependency".to_owned())
        );
        assert_eq!(
            registry
                .select(MapId(154), NpcTemplateId(56), 0, 1)
                .unwrap(),
            &MenuAction::Custom("whis_special_skill".to_owned())
        );
    }

    #[test]
    fn all_static_interactive_npc_pairs_are_routed_or_runtime_special() {
        let catalog = GameCatalog::from_nosql_dir(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let registry = NpcMenuRegistry::from_catalog(&catalog);

        for (map_id, map) in &catalog.maps {
            for &npc_id in &map.npc_ids {
                let runtime_special = matches!(npc_id.0, 0..=5 | 7..=9 | 13..=23 | 25 | 26 | 28 | 30..=39 | 46..=65)
                    || (npc_id.0 == 21
                        && matches!(map_id.0, 5 | 42 | 43 | 44 | 84 | 112 | 174 | 181))
                    || (npc_id.0 == 53 && matches!(map_id.0, 19 | 126))
                    || (npc_id.0 == 66 && matches!(map_id.0, 0 | 7 | 14 | 148 | 149 | 151 | 152));
                let non_interactive = matches!(npc_id.0, 6 | 91);

                assert!(
                    runtime_special
                        || non_interactive
                        || registry.resolve(*map_id, npc_id, 0).is_some(),
                    "missing Rust route for map {} NPC {}",
                    map_id.0,
                    npc_id.0
                );
            }
        }
    }
}
