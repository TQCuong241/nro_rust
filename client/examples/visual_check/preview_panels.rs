use super::*;
use cuongbro_client_rust::state::ItemEntry;
use nro_domain::NpcTemplateId;

pub fn setup_hud_reference(state: &mut GameState) {
    let mut templates: Vec<_> = state
        .skill_templates
        .values()
        .filter(|template| i16::from(template.class_id) == i16::from(state.player.class_id))
        .cloned()
        .collect();
    templates.sort_by_key(|template| (template.order, template.id));
    state.player.skills = templates
        .iter()
        .take(5)
        .filter_map(|template| {
            let level = template.levels.first()?;
            Some(cuongbro_client_rust::state::LearnedSkill {
                template_id: template.id,
                skill_id: level.skill_id,
                point: level.point,
                name: template.name.clone(),
                icon_id: template.icon_id,
                cooldown_ms: level.cooldown_ms.max(0) as u64,
                mana_use: level.mana_use,
                dx: level.dx,
                dy: level.dy,
                ..Default::default()
            })
        })
        .collect();
    state.player.skill_shortcuts = Some(std::array::from_fn(|slot| {
        let index = match slot {
            0..=3 => slot,
            7 => 4,
            _ => return None,
        };
        state
            .player
            .skills
            .get(index)
            .map(|skill| skill.template_id)
    }));
    for item in state.player.inventory.iter_mut().flatten() {
        if state
            .item_templates
            .get(&item.template_id)
            .is_some_and(|template| template.item_type == 6)
        {
            item.quantity = 2;
        }
    }
    state.target = Default::default();
    state.target.npc_index = state
        .map
        .npcs
        .iter()
        .find(|npc| npc.template_id == 4)
        .map(|npc| npc.index);
}

pub fn setup(
    args: &[String],
    catalog: &GameCatalog,
    state: &mut GameState,
    assets: &mut AssetStore,
    network: &mut NetworkSession,
    ui: &mut UiController,
) {
    let Some(panel) = argument(args, "--panel") else {
        return;
    };
    state.player.gold = 818_380_000;
    state.player.gems = 197_713;
    state.player.ruby = 16_259;
    match panel {
        "trade-invite" | "trade" | "trade-review" | "trade-empty" => {
            let id = nro_domain::PlayerId(42);
            state.mod_config.mobile_mode = args.iter().any(|arg| arg == "--touch-hud");
            state
                .head_avatars
                .insert(state.effective_player_head(), 516);
            state.head_avatars.insert(42, 520);
            state.remote_players.insert(
                42,
                cuongbro_client_rust::state::RemotePlayer {
                    id: 42,
                    name: "NgocMinh".to_owned(),
                    head: 42,
                    ..Default::default()
                },
            );
            let packet = if panel == "trade-invite" {
                nro_services::encode_trade_invite(id)
            } else {
                nro_services::encode_trade_open(id)
            };
            dispatch_server_message(state, assets, network, &packet);
            if matches!(panel, "trade" | "trade-review") {
                state.player.gold = 1_168_500_000;
                state.trade.my_locked = panel == "trade-review";
                state.trade.my_gold = 2_500_000;
                let lookup = |icon, default| {
                    state
                        .item_templates
                        .values()
                        .filter(|t| t.icon_id == icon)
                        .map(|t| t.id)
                        .min()
                        .unwrap_or(default)
                };
                let glove = lookup(6318, 13);
                let red = lookup(3887, 12);
                let chest = lookup(6315, 0);
                let orb = lookup(421, 16);
                for (template_id, quantity, option_id, param) in
                    [(glove, 1, 0, 6250), (red, 12, 50, 8)]
                {
                    let slot = state.player.inventory.len();
                    let mut entry = ItemEntry {
                        slot,
                        template_id,
                        quantity,
                        options: vec![cuongbro_client_rust::state::ItemOptionValue {
                            option_id,
                            param,
                        }],
                        ..Default::default()
                    };
                    if template_id == glove {
                        entry
                            .options
                            .push(cuongbro_client_rust::state::ItemOptionValue {
                                option_id: 72,
                                param: 5,
                            });
                    }
                    state.player.inventory.push(Some(entry.clone()));
                    if state.trade.my_locked {
                        state.trade.my_items.push((slot as i8, entry))
                    } else {
                        state.trade.draft_items.push((slot as i8, entry))
                    }
                }
                let offer = nro_services::TradeOffer {
                    gold: 50_000_000,
                    items: vec![
                        nro_services::TradeOfferedItem {
                            slot: 2,
                            template_id: ItemTemplateId(chest),
                            quantity: 1,
                            options: vec![
                                nro_domain::ItemOption {
                                    option_id: 47,
                                    param: 1250,
                                },
                                nro_domain::ItemOption {
                                    option_id: 72,
                                    param: 3,
                                },
                            ],
                            created_at_ms: 0,
                        },
                        nro_services::TradeOfferedItem {
                            slot: 0,
                            template_id: ItemTemplateId(457),
                            quantity: 20,
                            options: vec![],
                            created_at_ms: 0,
                        },
                        nro_services::TradeOfferedItem {
                            slot: 1,
                            template_id: ItemTemplateId(orb),
                            quantity: 2,
                            options: vec![],
                            created_at_ms: 0,
                        },
                    ],
                };
                let locked = nro_services::encode_trade_locked(&offer)
                    .with_extended_item_options(true)
                    .with_wide_numbers(true, true);
                dispatch_server_message(state, assets, network, &locked);
            }
        }
        "functions" => state.active_panel = ActivePanel::MainMenu,
        "mod" | "mod-classic" => {
            state.active_panel = ActivePanel::ModSettings;
            state.mod_config.classic_menu = panel == "mod-classic";
            state.mod_config.mod_tab = 3;
        }
        "stats" => state.active_panel = ActivePanel::CharacterStats,
        "pet" => {
            state.player.have_pet = true;
            state.pet.loaded = true;
            state.pet.name = "Đệ tử mẫu".to_owned();
            state.pet.level_text = "Siêu cấp 1".to_owned();
            state.pet.power = 1_500_000_000;
            state.pet.potential = 250_000;
            state.pet.base_hp = 200_000;
            state.pet.base_mp = 150_000;
            state.pet.base_damage = 12_000;
            state.pet.hp = 180_000;
            state.pet.max_hp = 220_000;
            state.pet.mp = 140_000;
            state.pet.max_mp = 160_000;
            state.pet.damage = 15_000;
            state.pet.stamina = 850;
            state.pet.max_stamina = 1000;
            state.active_panel = ActivePanel::Pet;
        }
        "clan" => {
            state.active_panel = ActivePanel::Clan;
        }
        "capsule" => {
            let map0 = catalog.maps.get(&MapId(0)).expect("map 0");
            let map5 = catalog.maps.get(&MapId(5)).expect("map 5");
            let packet =
                nro_services::encode_capsule_map_list(&[(map0, false), (map5, true)]).unwrap();
            dispatch_server_message(state, assets, network, &packet);
        }
        "radar" => {
            let repo = MemoryPlayerRepository::new();
            repo.create(&NewPlayer {
                account_id: AccountId(99),
                name: "Preview".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
            let player = repo.load_by_account(AccountId(99)).unwrap().unwrap();
            let packet = nro_services::radar::encode_radar_collection(catalog, &player)
                .unwrap()
                .with_extended_item_options(true);
            dispatch_server_message(state, assets, network, &packet);
        }
        "zones" | "zones-long" => {
            let mut map = catalog
                .maps
                .get(&MapId(
                    i16::try_from(state.map.map_id).expect("preview map id"),
                ))
                .expect("preview map")
                .clone();
            if panel == "zones-long" {
                map.zones = 30;
            }
            let populations = (0..map.zones)
                .map(|zone| (nro_domain::ZoneId(zone), (zone as usize * 7) % 15))
                .collect::<std::collections::HashMap<_, _>>();
            let packet = nro_services::encode_zone_list(&map, &populations);
            dispatch_server_message(state, assets, network, &packet);
        }
        "shop" | "shop-special" => {
            let shop_type = if panel == "shop-special" { 3 } else { 0 };
            let shop = if let Some(id) = argument(args, "--shop-id") {
                catalog
                    .shops
                    .get(&id.parse().expect("shop id"))
                    .expect("preview shop")
            } else {
                catalog
                    .shops
                    .values()
                    .filter(|shop| shop.shop_type == shop_type)
                    .max_by_key(|shop| {
                        (
                            shop.tabs
                                .iter()
                                .map(|tab| tab.offers.len())
                                .max()
                                .unwrap_or(0),
                            -i32::from(shop.id),
                        )
                    })
                    .expect("catalog shop")
            };
            state.npc_dialog = Some(cuongbro_client_rust::state::NpcDialog {
                npc_id: shop.npc_id.0,
                avatar: catalog.npcs.get(&shop.npc_id).map(|npc| npc.avatar),
                ..Default::default()
            });
            let packet = nro_services::encode_shop(
                catalog,
                shop,
                match state.player.gender {
                    1 => Gender::Namek,
                    2 => Gender::Saiyan,
                    _ => Gender::Earth,
                },
                true,
            )
            .unwrap()
            .with_wide_numbers(true, true)
            .with_extended_item_options(true);
            dispatch_server_message(state, assets, network, &packet);
            if let Some(tab) = argument(args, "--shop-tab") {
                let tab: usize = tab.parse().expect("shop tab");
                assert!(tab < state.shop.as_ref().unwrap().tabs.len());
                state.shop.as_mut().unwrap().active_tab = tab;
            }
        }
        "inventory" | "inventory-long" => {
            state.active_panel = ActivePanel::Inventory;
            if panel == "inventory-long" {
                state.player.inventory.resize(60, None);
                state.player.inventory[59] = Some(ItemEntry {
                    slot: 59,
                    template_id: 13,
                    quantity: 99,
                    ..Default::default()
                });
            }
        }
        "equipment" => state.active_panel = ActivePanel::Equipment,
        "box" => state.active_panel = ActivePanel::Box,
        "npc" | "npc-many" | "npc-long" => {
            let (id, npc) = catalog
                .npcs
                .iter()
                .find(|(_, npc)| npc.name == "Bà Hạt Mít")
                .expect("native witch NPC");
            let mut options = vec![
                "Sách\nTuyệt Kỹ".to_owned(),
                "Cửa hàng\nBùa".to_owned(),
                "Nâng cấp\nVật phẩm".to_owned(),
                "Bông tai\nPorata".to_owned(),
                "Làm phép\nNhập đá".to_owned(),
                "Nhập\nNgọc Rồng".to_owned(),
            ];
            if panel == "npc-many" {
                options.extend((6..20).map(|index| format!("Lựa chọn\n{}", index + 1)));
            }
            let say = if panel == "npc-long" {
                "Ngươi tìm ta có việc gì?\n".repeat(30)
            } else {
                "Ngươi tìm ta có việc gì ?".to_owned()
            };
            let packet = nro_services::encode_npc_menu(
                NpcTemplateId(id.0),
                &say,
                options.iter().map(String::as_str),
            )
            .unwrap();
            let mut payload = packet.payload.to_vec();
            payload.extend_from_slice(&npc.avatar.to_be_bytes());
            dispatch_server_message(
                state,
                assets,
                network,
                &nro_protocol::Message::new(32, payload),
            );
        }
        "skills" | "skills-reference" => {
            state.active_panel = ActivePanel::Skills;
            if panel == "skills-reference" {
                state.player.class_id = 1;
                state.player.rank = 54174;
                state.player.potential = 32_962_343;
                state.player.gold = 650_590;
                state.player.gems = 1;
                state.player.ruby = 13;
                let mut templates: Vec<_> = state
                    .skill_templates
                    .values()
                    .filter(|template| template.class_id == 1)
                    .collect();
                templates.sort_by_key(|template| (template.order, template.id));
                state.player.skills = templates
                    .iter()
                    .take(3)
                    .enumerate()
                    .map(|(index, template)| {
                        let point = if index == 0 { 2 } else { 1 };
                        let level = template
                            .levels
                            .iter()
                            .find(|level| level.point == point)
                            .unwrap();
                        cuongbro_client_rust::state::LearnedSkill {
                            template_id: template.id,
                            skill_id: level.skill_id,
                            point,
                            name: template.name.clone(),
                            icon_id: template.icon_id,
                            cooldown_ms: level.cooldown_ms.max(0) as u64,
                            mana_use: level.mana_use,
                            dx: level.dx,
                            dy: level.dy,
                            ..Default::default()
                        }
                    })
                    .collect();
            }
        }
        "quests" => state.active_panel = ActivePanel::Quests,
        _ => panic!("unknown preview panel: {panel}"),
    }
    if args.iter().any(|argument| argument == "--large-balances") {
        state.player.gold = 1_490_000_000;
        state.player.gems = 99_980_000;
        state.player.ruby = 107_770_000;
    }
    if let Some(template_id) = argument(args, "--inspect-skill") {
        let template_id = template_id.parse().expect("skill template id");
        assert!(
            ui.inspect_skill(state, template_id),
            "missing preview skill {template_id}"
        );
    }
    if let Some(slot) = argument(args, "--inspect-shop") {
        let slot = slot.parse().expect("shop offer index");
        let tab = state.shop.as_ref().unwrap().active_tab;
        assert!(
            ui.inspect_shop_offer(state, tab, slot),
            "missing preview shop offer {tab}/{slot}"
        );
    }
    if let Some(slot) = argument(args, "--inspect-bag") {
        let slot = slot.parse().expect("bag slot");
        if args.iter().any(|value| value == "--upgraded-item") {
            let mut item = state
                .player
                .equipment
                .iter()
                .flatten()
                .next()
                .unwrap()
                .clone();
            item.slot = slot;
            if let Some(first) = item.options.first_mut() {
                first.param = first.param.saturating_add(10);
            }
            item.options.extend([
                cuongbro_client_rust::state::ItemOptionValue {
                    option_id: 72,
                    param: 12,
                },
                cuongbro_client_rust::state::ItemOptionValue {
                    option_id: 107,
                    param: 7,
                },
                cuongbro_client_rust::state::ItemOptionValue {
                    option_id: 102,
                    param: 4,
                },
            ]);
            state.player.inventory[slot] = Some(item);
        }
        assert!(
            ui.inspect_bag_item(state, slot),
            "missing preview bag slot {slot}"
        );
    }
}
