use cuongbro_client_rust::{
    assets::AssetStore,
    controller::dispatch_server_message,
    display::{DisplayOptions, argument},
    input::handle_game_input,
    network::NetworkSession,
    performance::FrameProfiler,
    render::{UiController, render_and_handle_ui},
    state::{ActivePanel, GameState},
    view::viewport_pixels,
};
use macroquad::prelude::*;
use nro_data::GameCatalog;
use nro_domain::{AccountId, Gender, ItemStack, ItemTemplateId, MapId, Position};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use nro_services::{
    encode_client_ready_with_items, encode_data_update, encode_intrinsic_info, encode_item_updates,
    encode_login_bootstrap, encode_map_update, encode_skill_update,
};
use std::{collections::BTreeSet, path::Path, time::Instant};

#[path = "visual_check/preview_maps.rs"]
mod preview_maps;
use preview_maps::PreviewMapServer;
#[path = "visual_check/preview_panels.rs"]
mod preview_panels;
#[path = "visual_check/preview_special.rs"]
mod preview_special;

#[derive(Default)]
struct PreviewAssetServer {
    names: BTreeSet<String>,
    icons: BTreeSet<i32>,
    mobs: BTreeSet<u8>,
    backgrounds: BTreeSet<i16>,
    effects: BTreeSet<i16>,
    errors: Vec<String>,
}

impl PreviewAssetServer {
    fn respond(
        &mut self,
        data: &Path,
        catalog: &GameCatalog,
        state: &mut GameState,
        assets: &mut AssetStore,
        network: &mut NetworkSession,
    ) {
        let mut packets = Vec::new();
        for name in assets
            .requested_frame_images
            .iter()
            .cloned()
            .collect::<Vec<_>>()
        {
            if self.names.insert(name.clone()) {
                let frames = catalog
                    .image_frame_counts
                    .get(&name)
                    .copied()
                    .unwrap_or_default();
                match nro_services::encode_image_by_name(data, assets.zoom_level, &name, frames) {
                    Ok(packet) => packets.push(packet),
                    Err(error) => self.errors.push(format!("named image {name}: {error}")),
                }
            }
        }
        for id in assets.requested_icons.iter().copied().collect::<Vec<_>>() {
            if self.icons.insert(id) {
                match nro_services::encode_icon_template(data, assets.zoom_level, id) {
                    Ok(packet) => packets.push(packet),
                    Err(error) => self.errors.push(format!("icon {id}: {error}")),
                }
            }
        }
        for id in assets.requested_mobs.iter().copied().collect::<Vec<_>>() {
            if self.mobs.insert(id) {
                match nro_services::encode_mob_template(data, assets.zoom_level, id) {
                    Ok(packet) => packets.push(packet),
                    Err(error) => self.errors.push(format!("mob {id}: {error}")),
                }
            }
        }
        for id in assets
            .requested_bg_items
            .iter()
            .copied()
            .collect::<Vec<_>>()
        {
            if self.backgrounds.insert(id) {
                match nro_services::encode_item_background_template(data, assets.zoom_level, id) {
                    Ok(packet) => packets.push(packet),
                    Err(error) => self.errors.push(format!("background {id}: {error}")),
                }
            }
        }
        for id in assets
            .requested_world_effects
            .iter()
            .copied()
            .collect::<Vec<_>>()
        {
            if self.effects.insert(id) {
                let template = if (42..=46).contains(&id) { 106 } else { id };
                match nro_services::encode_effect_template(
                    data,
                    assets.zoom_level,
                    id,
                    template,
                    231,
                ) {
                    Ok(packet) => packets.push(packet),
                    Err(error) => self.errors.push(format!("effect {id}: {error}")),
                }
            }
        }
        for packet in packets {
            dispatch_server_message(state, assets, network, &packet);
        }
    }

    fn report(&self, state: &GameState, assets: &AssetStore) -> String {
        format!(
            "map={} ({})\nbackground={},{}\nactor_y_offset={}\nposition={},{}\noutfit={},{},{}\nskills={:?}\nnpcs={:?}\nmob_templates={:?}\nicon_responses={:?}\nmob_responses={:?}\npending_icons={:?}\npending_mobs={:?}\npending_backgrounds={:?}\nerrors={:?}\n",
            state.map.map_id,
            state.map.map_name,
            state.map.bg_id,
            state.map.bg_type,
            state.map.actor_y_offset(),
            state.player.x,
            state.player.y,
            state.player.head,
            state.player.body,
            state.player.leg,
            state
                .player
                .skills
                .iter()
                .map(|skill| (skill.skill_id, skill.icon_id))
                .collect::<Vec<_>>(),
            state
                .map
                .npcs
                .iter()
                .map(|npc| npc.template_id)
                .collect::<Vec<_>>(),
            state
                .map
                .mobs
                .iter()
                .map(|mob| mob.template_id)
                .collect::<BTreeSet<_>>(),
            self.icons,
            self.mobs,
            assets.requested_icons,
            assets.requested_mobs,
            assets.requested_bg_items,
            self.errors,
        )
    }
}

fn config() -> Conf {
    DisplayOptions::from_args(&std::env::args().collect::<Vec<_>>())
        .window_conf("CuongBro Rust - Offline UI Check")
}

fn preview_frame_limit(args: &[String]) -> Option<u64> {
    argument(args, "--frames")
        .or_else(|| argument(args, "--smoke-frames"))
        .and_then(|value| value.parse().ok())
}

#[macroquad::main(config)]
async fn main() {
    let data = Path::new("../server/data");
    let catalog = GameCatalog::from_nosql_dir(data).expect("game data");
    let repository = MemoryPlayerRepository::new();
    let args: Vec<String> = std::env::args().collect();
    let hud_reference = args.iter().any(|argument| argument == "--hud-reference");
    let player_gender = match argument(&args, "--player-gender") {
        Some("1") => Gender::Namek,
        Some("2") => Gender::Saiyan,
        _ => {
            if hud_reference {
                Gender::Saiyan
            } else {
                Gender::Earth
            }
        }
    };
    repository
        .create(&NewPlayer {
            account_id: AccountId(77),
            name: "CuongBro".to_owned(),
            gender: player_gender,
            head: 0,
        })
        .unwrap();
    let mut player = repository.load_by_account(AccountId(77)).unwrap().unwrap();
    let mut display = DisplayOptions::from_args(&args);
    player.map_id = MapId(
        args.windows(2)
            .find(|pair| pair[0] == "--map")
            .and_then(|pair| pair[1].parse().ok())
            .unwrap_or(if hud_reference { 23 } else { 39 }),
    );
    player.position = Position {
        x: if hud_reference { 280 } else { 400 },
        y: if player.map_id == MapId(39) { 384 } else { 336 },
    };
    if let Some(target) = argument(&args, "--near-gate-to") {
        let target = MapId(target.parse().expect("target map ID"));
        let gate = catalog.maps[&player.map_id]
            .waypoints
            .iter()
            .find(|gate| gate.target_map_id == target)
            .expect("preview map gate");
        let center_x = ((i32::from(gate.min_x) + i32::from(gate.max_x)) / 2) as i16;
        player.position = Position {
            x: if gate.is_enter {
                center_x
            } else if gate.min_x <= 24 {
                gate.max_x + 40
            } else {
                gate.min_x - 40
            },
            y: gate.max_y,
        };
    }
    if let Some(position) = argument(&args, "--position") {
        let coordinates: Vec<i16> = position
            .split(',')
            .map(|value| value.parse().expect("position coordinate"))
            .collect();
        assert_eq!(coordinates.len(), 2, "position must be x,y");
        player.position = Position {
            x: coordinates[0],
            y: coordinates[1],
        };
    }
    player.hp = 180;
    player.max_hp = 230;
    player.mp = 80;
    player.max_mp = 100;
    if hud_reference {
        player.hp = player.max_hp;
        player.mp = player.max_mp;
        player.magic_tree.current_peas = 5;
    }
    for (slot, template) in [13, 12, 6, 0, 194, 542, 590].into_iter().enumerate() {
        player.inventory.push(ItemStack {
            slot: slot as u16,
            template_id: ItemTemplateId(template),
            quantity: 5,
            options: vec![],
            created_at_ms: 0,
        });
    }
    if let Some(id) = argument(&args, "--mount-check") {
        let id = id.parse::<i16>().expect("mount item ID");
        let template = catalog
            .items
            .get(&ItemTemplateId(id))
            .or_else(|| {
                catalog.items.values().find(|template| {
                    matches!(template.item_type, 23 | 24)
                        && template.part >= 0
                        && template.part.checked_add(30000) == Some(id)
                })
            })
            .filter(|template| matches!(template.item_type, 23 | 24))
            .expect("mount must have a real item template");
        player.equipment.retain(|item| item.slot != 9);
        player.equipment.push(ItemStack {
            slot: 9,
            template_id: template.id,
            quantity: 1,
            options: vec![],
            created_at_ms: 0,
        });
    }
    let viewport = viewport_pixels();
    let resource_zoom = display.resource_zoom(viewport.x, viewport.y);
    let mut assets =
        if let Some(root) = args.windows(2).find(|pair| pair[0] == "--standalone-cache") {
            let mut assets = AssetStore::standalone(resource_zoom, &root[1]);
            assets.configure_server("127.0.0.1", 14445);
            assets
        } else {
            AssetStore::discover(resource_zoom)
        };
    assets.low_graphics = args.iter().any(|argument| argument == "--low-graphics");
    let mut state = GameState::new("offline".to_owned(), 14445);
    state.login.offline_preview = true;
    state.login.background_id = 0;
    let (mut network, requests) = NetworkSession::local();
    let mut packets = encode_login_bootstrap(&catalog, data).unwrap();
    packets.push(encode_data_update(data).unwrap());
    packets.push(encode_map_update(&catalog).unwrap());
    packets.push(encode_skill_update(&catalog).unwrap());
    packets.extend(encode_item_updates(&catalog).unwrap());
    packets.extend(encode_client_ready_with_items(&catalog, data, &player, 237, &[]).unwrap());
    packets.push(encode_intrinsic_info(&catalog, &player).unwrap());
    let mut map_server = PreviewMapServer::new(player);
    let mut asset_server = PreviewAssetServer::default();
    for packet in packets {
        let packet = packet
            .with_wide_numbers(true, true)
            .with_extended_item_options(true);
        dispatch_server_message(&mut state, &mut assets, &mut network, &packet);
    }
    asset_server.errors.extend(map_server.poll(
        &catalog,
        data,
        &requests,
        &mut state,
        &mut assets,
        &mut network,
    ));
    if let Some(outfit) = argument(&args, "--outfit") {
        let parts: Vec<i16> = outfit
            .split(',')
            .map(|value| value.parse().expect("part ID"))
            .collect();
        assert_eq!(parts.len(), 3, "outfit must be head,body,leg");
        for (part, kind) in parts.iter().zip([0, 1, 2]) {
            assert_eq!(
                assets.parts[*part as usize].part_type, kind,
                "incorrect part type"
            );
        }
        state.player.head = parts[0];
        state.player.body = parts[1];
        state.player.leg = parts[2];
    }
    if let Some(index) = argument(&args, "--select-mob").and_then(|value| value.parse().ok()) {
        state.target.mob_index = Some(index);
    }
    if argument(&args, "--facing") == Some("left") {
        state.player.dir = -1;
    }
    if let Some(screen) = argument(&args, "--screen") {
        state.username = "CuongBro".to_owned();
        state.login.remembered_username = state.username.clone();
        state.password.clear();
        match screen {
            "title" | "title-new" | "title-guest" => {
                state.screen = cuongbro_client_rust::state::ScreenMode::Login;
                if screen != "title" {
                    state.username.clear();
                    state.login.remembered_username.clear();
                }
                if screen == "title-guest" {
                    state.login.guest_username = "preview-guest".to_owned();
                }
            }
            "login" => {
                state.screen = cuongbro_client_rust::state::ScreenMode::Login;
                state.login.stage = cuongbro_client_rust::login::LoginStage::Credentials;
                state.username.clear();
            }
            "register" => {
                state.screen = cuongbro_client_rust::state::ScreenMode::Login;
                state.login.stage = cuongbro_client_rust::login::LoginStage::Registration;
            }
            "create" => state.screen = cuongbro_client_rust::state::ScreenMode::CreateChar,
            "accounts" | "accounts-long" => {
                state.screen = cuongbro_client_rust::state::ScreenMode::Login;
                state.login.stage = cuongbro_client_rust::login::LoginStage::Accounts;
                state
                    .login
                    .accounts
                    .push(cuongbro_client_rust::rms::SavedAccount {
                        username: "CuongBro".to_owned(),
                        password: "preview-only".to_owned(),
                        server_name: "Ngọc Rồng Chill".to_owned(),
                        host: "offline".to_owned(),
                        port: 14445,
                    });
                if screen == "accounts-long" {
                    for index in 1..30 {
                        state
                            .login
                            .accounts
                            .push(cuongbro_client_rust::rms::SavedAccount {
                                username: format!("CuongBro{index:02}"),
                                password: "preview-only".to_owned(),
                                server_name: "Ngọc Rồng Chill".to_owned(),
                                host: "offline".to_owned(),
                                port: 14445,
                            });
                    }
                }
            }
            "account-editor" => {
                state.screen = cuongbro_client_rust::state::ScreenMode::Login;
                cuongbro_client_rust::login::edit_account(&mut state, None);
            }
            "endpoint" => {
                state.screen = cuongbro_client_rust::state::ScreenMode::Login;
                state.login.stage = cuongbro_client_rust::login::LoginStage::Endpoint;
                state.login.endpoint_input = "127.0.0.1:14445".to_owned();
            }
            "servers" | "options" | "account-servers" => {
                state.screen = cuongbro_client_rust::state::ScreenMode::Login;
                state.login.stage = match screen {
                    "servers" => cuongbro_client_rust::login::LoginStage::Servers,
                    "options" => cuongbro_client_rust::login::LoginStage::Options,
                    _ => cuongbro_client_rust::login::LoginStage::AccountServers,
                };
                if screen != "options" {
                    state.server_list_line = "Ngọc Rồng Chill:offline:14445:0,Máy chủ 2:preview2:14445:0,Máy chủ 3:preview3:14445:0,Máy chủ 4:preview4:14445:0".to_owned();
                } else {
                    state.login.selected = usize::from(!assets.low_graphics);
                }
            }
            "resources" => {
                state.screen = cuongbro_client_rust::state::ScreenMode::Login;
                state.resources.phase = cuongbro_client_rust::resources::ResourcePhase::Downloading;
                state.resources.total = 100;
                state.resources.received = 67;
            }
            "wait" => state.screen = cuongbro_client_rust::state::ScreenMode::Loading,
            "notice" | "notice-long" => {
                state.screen = cuongbro_client_rust::state::ScreenMode::Login;
                state.login.stage = cuongbro_client_rust::login::LoginStage::Credentials;
                state.modal_notice = Some(if screen == "notice" {
                    "Tài khoản hoặc mật khẩu không chính xác. Vui lòng kiểm tra và thử lại."
                        .to_owned()
                } else {
                    (1..=30)
                        .map(|index| format!("Dòng {index:02}: Nội dung thông báo gốc từ máy chủ."))
                        .collect::<Vec<_>>()
                        .join("\n")
                });
            }
            _ => {}
        }
    }
    if let Some(selected) =
        argument(&args, "--login-selection").and_then(|value| value.parse::<usize>().ok())
    {
        state.login.selected = selected;
    }
    if let Some(scroll) =
        argument(&args, "--account-scroll").and_then(|value| value.parse::<usize>().ok())
    {
        state.login.account_scroll = scroll;
    }
    if let Some(gender) = argument(&args, "--gender")
        .and_then(|value| value.parse::<i8>().ok())
        .filter(|gender| (0..=2).contains(gender))
    {
        state.new_char_gender = gender;
    }
    if let Some(hair) = argument(&args, "--hair")
        .and_then(|value| value.parse::<i8>().ok())
        .filter(|hair| (0..=2).contains(hair))
    {
        state.new_char_hair = hair;
    }
    if let Some(background) = argument(&args, "--login-background")
        .and_then(|value| value.parse::<i8>().ok())
        .filter(|background| [0, 1, 2, 3, 4, 7, 8].contains(background))
    {
        state.login.background_id = background;
    }
    let mut ui = UiController::new(assets.load_font());
    let warmup_frames = argument(&args, "--warmup-frames")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(120);
    let mut profiler = argument(&args, "--benchmark-frames")
        .and_then(|value| value.parse::<usize>().ok())
        .map(|frames| FrameProfiler::new(warmup_frames, frames.clamp(1, 100_000)));
    let frame_limit = preview_frame_limit(&args);
    if args.iter().any(|arg| arg == "--inventory") {
        state.active_panel = ActivePanel::Inventory;
    }
    if hud_reference {
        preview_panels::setup_hud_reference(&mut state);
    }
    preview_panels::setup(
        &args,
        &catalog,
        &mut state,
        &mut assets,
        &mut network,
        &mut ui,
    );
    if let Some(offset) = argument(&args, "--panel-scroll") {
        ui.scroll_panel_to(&state, offset.parse().expect("panel scroll offset"));
    }
    if let Some(kind) = argument(&args, "--crystal") {
        use cuongbro_client_rust::{
            crystal_forge::{Mode, Phase},
            state::{ItemEntry, ItemOptionValue},
        };
        let insert = kind.starts_with("insert");
        state.active_panel = ActivePanel::Combine;
        state.combine.npc_id = 21;
        state.combine.forge.mode = Some(if insert { Mode::Insert } else { Mode::Drill });
        state.player.gold = 1_168_500_000;
        state.player.gems = 1_280;
        state.player.ruby = 800;
        state.player.inventory = [650, 651, 657, 658, 656, 555, 556, 562, 441, 442, 443, 444, 445, 446, 447, 16].into_iter().enumerate().map(|(slot,template_id)| {
            let options = if slot<8 {
                vec![
                    ItemOptionValue {option_id:72, param:[5,4,6,4,3,2,1,5][slot]},
                    ItemOptionValue {option_id:107,param:[5,3,7,2,0,4,3,1][slot]},
                    ItemOptionValue {option_id:102,param:[2,1,4,1,0,3,2,1][slot]},
                ]
            } else {vec![]};
            Some(ItemEntry {slot,template_id,options,quantity:if slot<8 {1}else{[15,13,10,4,5,21,6,3][slot-8]},..Default::default()})
        }).collect();
        state.combine.selected_bag_slots = if insert {vec![0,8]}else{vec![0]};
        state.combine.forge.material_tab = insert;
        if kind.ends_with("-auto") {
            cuongbro_client_rust::crystal_forge::preview(&mut state,true);
            state.combine.forge.phase=Phase::Targets(if insert {vec![(3,0),(4,1),(5,2)]} else {vec![(6,0),(7,1),(8,2)]});
            state.combine.forge.selected_goal=Some(if insert {5}else{7});
            state.combine.forge.cost=if insert{"+5% hút HP · Sao pha lê đỏ (cần 10 ngọc)"}else{"Tỉ lệ thành công 5% · Cần 90.000.000 vàng · 6 ngọc"}.into();
        }
        if kind == "album" || kind == "album-progress" {
            use cuongbro_client_rust::state::NpcDialog;
            let complete = kind == "album";
            if complete {
                state.player.visuals.set_effect = 9;
            }
            state.active_panel = ActivePanel::NpcMenu;
            state.npc_dialog = Some(NpcDialog {
                npc_id: 21,
                say: if complete {
                    "Bộ sưu tập Trụ Cột • 7/7\nĐã mở Vòng Băng Tuyết. Chọn 1 bộ vĩnh viễn. Bạn được xem lại trước khi xác nhận."
                } else {
                    "Bộ sưu tập Trụ Cột • 5/7\nCòn thiếu Shinobu, Giyu.\nMở Hộp Quà Giáng Sinh hoặc Hòm Noel 2026. Đủ 7 bộ khác nhau nhận Vòng Băng Tuyết và 1 bộ vĩnh viễn tự chọn. Bản có hạn vẫn được tính."
                }.into(),
                options: if complete {
                    nro_data::noel::COSTUME_NAMES.iter().map(|name| name.split_whitespace().last().unwrap().to_owned()).chain(["Quay lại".into()]).collect()
                } else { vec!["Quay lại".into()] },
                ..Default::default()
            });
        }
        if kind.ends_with("-done") {
            state.player.inventory[0].as_mut().unwrap().options[2].param=5;
            state.player.inventory[8].as_mut().unwrap().quantity-=3;
            state.player.gems-=30;
            state.combine.forge.status="Đạt mốc • Từ 2 lên 5/5 sao • 3 viên · 30 ngọc · 0 hồng ngọc".into();
        }
    }
    let input_report = argument(&args, "--input-report");
    let mut seen_keys = BTreeSet::new();
    let starting_x = state.player.x;
    let mut minimum_x = starting_x;
    let mut maximum_x = starting_x;
    let combat_skill = argument(&args, "--combat-skill")
        .map(|value| value.parse::<i16>().expect("combat skill ID"));
    let combat_start = argument(&args, "--combat-start")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(120);
    let combat_captures = argument(&args, "--combat-captures").map(Path::new);
    if let Some(directory) = combat_captures {
        std::fs::create_dir_all(directory).expect("combat capture directory");
    }
    let mut combat_report = String::new();
    let mut special_preview = preview_special::PreviewSpecial::new(&args);
    state.mod_config.show_fps = display.show_fps;
    loop {
        let frame_start = Instant::now();
        display.handle_shortcuts(&mut state.mod_config.show_fps);
        ui.set_ui_scale(display.ui_scale);
        state.tick += 1;
        if input_report.is_some() {
            for key in get_keys_pressed() {
                seen_keys.insert(format!("{key:?}"));
            }
        }
        cuongbro_client_rust::mob::sync_visuals(&mut state, &mut assets);
        cuongbro_client_rust::world_effects::sync(&mut state, &mut assets, &mut network);
        if let Some(preview) = &mut special_preview {
            preview.step(&mut state, &mut assets, &mut network);
        } else if let Some(skill_id) = combat_skill {
            if state.tick == combat_start {
                let mob = state
                    .map
                    .mobs
                    .first_mut()
                    .expect("combat preview needs a map with mobs");
                mob.conditions.immobile = true;
                state.target.mob_index = Some(mob.index);
                state.player.x = mob.x - 120;
                state.player.y = mob.y
                    - if args.iter().any(|value| value == "--combat-fly") {
                        60
                    } else {
                        0
                    };
                state.player.hp = 1000;
                state.player.max_hp = 1000;
                state.player.mp = 500;
                state.player.max_mp = 500;
                state
                    .player
                    .motion
                    .reset(state.player.x, state.player.y, true);
                state.camera = Default::default();
                let index = mob.index;
                let actor = state.player.id;
                cuongbro_client_rust::combat_runtime::begin_attack(
                    &mut state,
                    actor,
                    skill_id,
                    vec![index],
                    Vec::new(),
                );
            }
            if state.tick == combat_start + 40 {
                if let Some(mob) = state.map.mobs.first_mut() {
                    let visual = state.mob_visuals.get(&mob.template_id).unwrap();
                    mob.set_attack(
                        state.player.id,
                        state.player.x,
                        state.player.y,
                        visual.width,
                        visual.height,
                        120,
                        20,
                    );
                }
            }
            if state.tick == combat_start + 60 {
                state.player.status_effects.protection = true;
                state.map.mobs[0].status_effects.asleep = true;
            }
            cuongbro_client_rust::controller::dispatch_queued(
                &mut state,
                &mut assets,
                &mut network,
            );
            cuongbro_client_rust::input::step_movement(
                &mut state,
                &mut network,
                Default::default(),
                0.01,
            );
            cuongbro_client_rust::world_effects::sync(&mut state, &mut assets, &mut network);
            if state.tick >= combat_start {
                combat_report.push_str(&format!("frame={} tick={} player={},{} pose={} attack={:?} darts={} arrows={} overlays={} native={} hp={} mp={}\n",
                    state.tick - combat_start, state.simulation_tick, state.player.x, state.player.y, state.player.motion.frame,
                    state.player.attack_state.as_ref().map(|attack| (attack.animation_paint_id, attack.display_index)),
                    state.darts.len(), state.arrows.len(), state.server_effects.len(), state.world_effects.len(), state.player.hp, state.player.mp));
            }
        } else if (argument(&args, "--panel").is_some() || argument(&args, "--screen").is_some())
            && !args.iter().any(|argument| argument == "--interactive")
        {
            cuongbro_client_rust::input::step_movement(
                &mut state,
                &mut network,
                Default::default(),
                get_frame_time(),
            );
        } else {
            handle_game_input(&mut state, &mut network, get_frame_time());
        }
        asset_server.errors.extend(map_server.poll(
            &catalog,
            data,
            &requests,
            &mut state,
            &mut assets,
            &mut network,
        ));
        cuongbro_client_rust::map_transition::update(&mut state, &mut network);
        asset_server.respond(data, &catalog, &mut state, &mut assets, &mut network);
        if let Some(path) = input_report {
            minimum_x = minimum_x.min(state.player.x);
            maximum_x = maximum_x.max(state.player.x);
            if state.tick.is_multiple_of(30) {
                let report = format!(
                    "start_x={starting_x}\nx={}\ny={}\nmin_x={minimum_x}\nmax_x={maximum_x}\nkeys={seen_keys:?}\npanel={:?}\nitem_dialog_open={}\nmap={}\nloading={}\n",
                    state.player.x,
                    state.player.y,
                    state.active_panel,
                    state.item_dialog_open,
                    state.map.map_id,
                    state.map.is_loading,
                );
                std::fs::write(path, report).expect("write input diagnostics");
            }
        }
        clear_background(BLACK);
        render_and_handle_ui(&mut ui, &mut state, &mut assets, &mut network);
        if special_preview
            .as_ref()
            .is_some_and(|preview| preview.capture(state.tick))
        {
            if let Some(directory) = combat_captures {
                get_screen_data().export_png(
                    directory
                        .join(format!("special-{:03}.png", state.tick))
                        .to_str()
                        .unwrap(),
                );
            }
        }
        if let Some(directory) = combat_captures {
            if state.tick >= combat_start
                && [0, 1, 2, 4, 8, 12, 16, 24, 40, 48, 60, 64, 72]
                    .contains(&(state.tick - combat_start))
            {
                get_screen_data().export_png(
                    directory
                        .join(format!("combat-{:03}.png", state.tick - combat_start))
                        .to_str()
                        .unwrap(),
                );
            }
        }
        if let Some(path) = argument(&args, "--capture") {
            if frame_limit.is_some_and(|limit| state.tick >= limit) {
                get_screen_data().export_png(path);
            }
        }
        let update_draw_seconds = frame_start.elapsed().as_secs_f64();
        next_frame().await;
        if let Some(profiler) = &mut profiler {
            if profiler.record(frame_start.elapsed().as_secs_f64(), update_draw_seconds) {
                let report = format!(
                    "CuongBro offline renderer benchmark\n\
                     profile={}\nviewport={}x{}\nmap={}\nresource_zoom={}\n\
                     vsync_requested={}\nui_scale_preference={:.2}\nwarmup_frames={}\n\
                     inventory_open={}\nnpcs={}\nmobs={}\nremote_players={}\n{}\
                     Frame intervals include next_frame/present/scheduling.\n\
                     update_draw excludes renderer flush, GPU execution, and present.\n\
                     Offline scene only; not a Unity comparison or online combat benchmark.\n",
                    if cfg!(debug_assertions) {
                        "debug"
                    } else {
                        "release"
                    },
                    viewport_pixels().x,
                    viewport_pixels().y,
                    state.map.map_id,
                    assets.zoom_level,
                    display.vsync,
                    display.ui_scale,
                    warmup_frames,
                    state.active_panel == ActivePanel::Inventory,
                    state.map.npcs.len(),
                    state.map.mobs.len(),
                    state.remote_players.len(),
                    profiler.report().unwrap(),
                );
                println!("{report}");
                if let Some(output) = argument(&args, "--benchmark-output") {
                    std::fs::write(output, &report).expect("write benchmark report");
                }
                break;
            }
        }
        if frame_limit.is_some_and(|limit| state.tick >= limit) {
            break;
        }
    }
    if let Some(output) = argument(&args, "--asset-report") {
        let report = format!(
            "{}loading={}\npending_map_info={}\noffline_map_changes={}\nnamed_loaded={}\nnamed_pending={:?}\nwaypoints={:?}\n",
            asset_server.report(&state, &assets),
            state.map.is_loading,
            state.pending_map_info.is_some(),
            map_server.map_changes,
            assets.frame_images.len(),
            assets.requested_frame_images,
            state.map.waypoints,
        );
        std::fs::write(output, report).expect("write asset diagnostics");
    }
    if let Some(output) = argument(&args, "--combat-report") {
        if let Some(preview) = special_preview {
            preview.write_report(Path::new(output));
        } else {
            std::fs::write(output, combat_report).expect("write combat diagnostics");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_frame_limit_accepts_both_frame_flags() {
        for flag in ["--frames", "--smoke-frames"] {
            let args = ["visual_check", flag, "20"].map(str::to_owned);
            assert_eq!(preview_frame_limit(&args), Some(20));
        }
        assert_eq!(preview_frame_limit(&[]), None);
        assert_eq!(preview_frame_limit(&["--frames".to_owned()]), None);
    }
}
