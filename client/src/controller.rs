use crate::{
    assets::AssetStore,
    network::NetworkSession,
    protocol::{
        build_client_ok, build_finish_load_map, build_request_bg_template,
        build_request_map_template, build_update_data, build_update_item, build_update_map,
        build_update_skill, read_option_id,
    },
    state::{
        AchievementEntry, ActivePanel, BgItemDef, CapsuleDestination, ChatBubble, ClanFlagOption,
        ClanInfo, ClanInvite, ClanMember, ClanMessageEntry, ClanSummary, CombatFlagOption,
        CombineState, DetailedStatsSnapshot, EventProgressBar, GameState, GlobalChatMessage,
        ItemEntry, ItemOptionTemplate, ItemOptionValue, ItemTemplate, LearnedSkill, MabuEggInfo,
        MapItemEntity, MobEntity, MobTemplate, NpcDialog, NpcEntity, NpcTemplate, PetSkillSlot,
        PetState, PlacedBgItem, PlayerMenuState, RadarCardEntry, RadarCardOption, RadarPortrait, RemotePlayer,
        SaleConfirmation, ScreenMode, ShopOffer, ShopState, ShopTab, SkillLevelInfo, SkillTemplate,
        SocialContact, TILE_SIZE, TaskInfo, TradeState, TypedInputField, TypedInputForm, Waypoint,
        ZoneEntry, format_number_vi, parse_tile_set_info,
    },
};
use nro_protocol::{Message, MessageReader, ProtocolError};
use crate::clock::Instant;
use std::time::Duration;

pub fn dispatch_server_message(
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    msg: &Message,
) {
    if state.transport.lock_ticks == 0 && state.transport.pending.is_empty() {
        dispatch_now(state, assets, net, msg);
        return;
    }
    state.transport.pending.push_back(msg.clone());
    dispatch_queued(state, assets, net);
}

pub fn dispatch_queued(state: &mut GameState, assets: &mut AssetStore, net: &mut NetworkSession) {
    while state.transport.lock_ticks == 0 {
        let Some(message) = state.transport.pending.pop_front() else {
            break;
        };
        dispatch_now(state, assets, net, &message);
    }
}

fn dispatch_now(
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    msg: &Message,
) {
    state.push_packet_trace(true, msg.command, msg.payload.len());
    // The server sends the bag snapshot and local pickup confirmation in one ordered batch.
    if msg.command != -20 {
        state.mod_config.pending_discard_pickup = None;
    }
    let result = match msg.command {
        -29 => handle_not_login(state, msg),
        -28 => handle_not_map(state, assets, net, msg),
        -30 => {
            let is_sub0 = msg.payload.first() == Some(&0);
            let res = handle_subcommand(state, msg);
            if res.is_ok() && is_sub0 {
                net.send(crate::protocol::build_update_caption(state.player.gender));
            }
            res
        }
        -87 => handle_update_data(state, assets, net, msg),
        -83 => handle_call_dragon(state, msg),
        -82 => handle_tile_set_info(state, assets, msg),
        -77 | -93 => handle_asset_versions(assets, msg),
        -74 => crate::resources::handle_message(state, assets, net, msg),
        -31 => handle_bg_item_defs(state, msg),
        -34 => crate::magic_tree::handle_packet(state, msg),
        -32 => handle_bg_item_template(assets, msg),
        -67 => handle_icon_template(assets, msg),
        -66 => crate::world_effects::handle_packet(state, assets, msg),
        -128 => crate::world_effects::handle_attached(state, msg),
        113 => crate::world_effects::handle_positioned(state, msg),
        66 => assets.store_frame_image(&msg.payload).map(|_| ()),
        -90 => crate::character_visuals::handle_body(state, msg),
        -64 => crate::character_visuals::handle_bag(state, msg),
        -65 => crate::transport::handle_packet(state, msg),
        -105 => crate::transport::handle_time_transport(state, msg),
        -94 => crate::special_skills::handle_cooldown(state, msg),
        -95 => crate::summoned_mobs::handle_packet(state, msg),
        101 => crate::legacy_boss::handle_packet(state, msg),
        102 => crate::boss::handle_packet(state, msg),
        31 => crate::character_visuals::handle_follower(state, msg),
        24 => crate::character_visuals::handle_options(state, msg),
        125 => crate::character_visuals::handle_fusion(state, msg),
        127 => handle_radar_or_aura(state, msg),
        -124 => crate::status_effects::handle_packet(state, msg),
        -45 => crate::special_skills::handle_packet(state, msg),
        11 => assets.store_mob_template(&msg.payload).map(|()| {
            if let Some(id) = msg.payload.first() {
                if let Some(sprite) = assets.mob_sprites.get(id) {
                    state
                        .mob_visuals
                        .insert(*id, crate::mob::MobAnimation::from_data(*id, &sprite.data));
                }
            }
        }),
        -41 => handle_caption_levels(state, msg),
        -42 => handle_player_stats(state, msg),
        -3 => handle_add_tnsm(state, msg),
        -97 => msg
            .reader()
            .read_i32()
            .map(|points| state.player.activity_points = points),
        112 => handle_intrinsic_info(state, msg),
        -22 => {
            crate::map_transition::begin_receiving(state);
            Ok(())
        }
        -24 => handle_map_info(state, assets, net, msg),
        2 => {
            state.screen = ScreenMode::CreateChar;
            state.login.finish();
            state.login.creating_character = false;
            state.login.selected = 0;
            state.push_log("Tài khoản chưa có nhân vật - hãy tạo nhân vật mới");
            Ok(())
        }
        -102 => {
            state.login.finish();
            if msg.payload.first() == Some(&1) {
                state.login.is_guest = false;
                if let Ok(packet) =
                    crate::protocol::build_login(&state.username, &state.password, 0)
                {
                    net.send(packet);
                    state.login.waiting_since = Some(Instant::now());
                }
            } else {
                state
                    .modal_notice
                    .get_or_insert_with(|| "Đăng nhập thất bại".to_owned());
                state.screen = ScreenMode::Login;
                state.login.open(crate::login::LoginStage::Credentials);
            }
            Ok(())
        }
        -101 => (|| -> Result<(), ProtocolError> {
            let username = msg.reader().read_utf()?;
            state.login.guest_username = username.clone();
            state.login.is_guest = true;
            if !state.login.offline_preview {
                crate::rms::save_guest_username(&state.server_host, state.server_port, &username);
            }
            net.send(crate::protocol::build_login(&username, "", 1)?);
            state.login.waiting_since = Some(Instant::now());
            Ok(())
        })(),
        42 => {
            state.screen = ScreenMode::Login;
            state
                .login
                .open_registration(msg.payload.first() == Some(&1));
            Ok(())
        }
        -25 | -26 | 94 => handle_notice(state, msg),
        93 => handle_chat_vip(state, msg),
        38 => handle_tutorial_dialog(state, msg),
        32 => handle_npc_menu(state, msg),
        33 => handle_open_npc(state, msg),
        40 => handle_main_task(state, msg),
        41 => {
            handle_next_sub_task(state);
            Ok(())
        }
        43 => (|| -> Result<(), ProtocolError> {
            let mut r = msg.reader();
            let count = r.read_i16()?;
            if let Some(task) = &mut state.task {
                task.count = count;
            }
            Ok(())
        })(),
        -36 => handle_bag_update(state, msg),
        -37 => handle_body_update(state, msg),
        -35 => handle_box_update(state, msg),
        -43 => handle_item_confirmation(state, msg),
        7 => handle_sale_request(state, msg),
        6 => handle_currency_update(state, msg),
        95 => handle_gold_delta(state, msg),
        -5 => handle_player_join(state, msg),
        -6 => handle_player_exit(state, msg),
        -7 => handle_player_move(state, msg),
        -8 => handle_player_die_observer(state, msg),
        -17 => handle_self_die(state, msg),
        -16 => {
            state.player.hp = state.player.max_hp;
            state.player.mp = state.player.max_mp;
            state.player.dead = false;
            state.dead_menu_open = false;
            state.player.death_flight = None;
            state.player.status_effects = Default::default();
            state.player.attack_state = None;
            state.player.pending_hit = None;
            state.player.is_injure = 0;
            state
                .player
                .motion
                .reset(state.player.x, state.player.y, false);
            state
                .server_effects
                .push(crate::combat::ActiveServerEffect::new_on_char(
                    109,
                    state.player.id,
                    state.player.x,
                    state.player.y,
                    2,
                ));
            state.push_log("Đã hồi sinh");
            Ok(())
        }
        44 => handle_zone_chat(state, msg),
        92 => handle_global_chat(state, msg),
        54 => handle_player_attack_npc(state, msg),
        -60 => handle_player_attack_player(state, msg),
        45 => handle_npc_miss(state, msg),
        -9 => handle_mob_damaged(state, msg),
        -12 => handle_mob_died(state, msg),
        -13 => handle_mob_respawn(state, msg),
        -11 => handle_self_damaged_by_mob(state, msg),
        -10 => handle_player_damaged_by_mob(state, msg),
        56 => handle_character_damage(state, msg),
        81 | 82 | 85 | 86 | 87 => handle_mob_condition(state, msg),
        68 => handle_map_item_drop(state, msg),
        -20 => handle_map_item_picked(state, msg),
        -21 | -19 => handle_map_item_removed(state, msg),
        29 => handle_zone_list(state, msg),
        -44 => handle_shop_open(state, msg),
        -68 => (|| -> Result<(), ProtocolError> {
            let mut r = msg.reader();
            state.player.stamina = r.read_i16()?;
            Ok(())
        })(),
        -69 => (|| -> Result<(), ProtocolError> {
            let mut r = msg.reader();
            state.player.max_stamina = r.read_i16()?;
            Ok(())
        })(),
        -107 => handle_pet_info(state, msg),
        -109 => handle_pet_base_stats(state, msg),
        -57 => handle_clan_invite(state, msg),
        -53 => handle_my_clan(state, msg),
        -52 => handle_clan_member_update(state, msg),
        -51 => handle_clan_message(state, msg),
        -50 => handle_clan_member_list(state, msg),
        -47 => handle_clan_search_list(state, msg),
        -46 => handle_clan_flag_update(state, msg),
        -62 | -63 => handle_clan_image(state, msg),
        -86 => handle_trade(state, msg),
        -80 => handle_friends(state, msg),
        -99 => handle_enemies(state, msg),
        -91 => handle_capsule_map_list(state, msg),
        -116 => handle_boss_radar(state, msg),
        -76 => handle_achievements(state, msg),
        -100 => handle_consignment_page(state, msg),
        -125 => handle_typed_input(state, msg),
        -81 => handle_combine(state, msg),
        -103 => handle_combat_flag(state, msg),
        -79 => handle_player_menu(state, msg),
        -122 => handle_mabu_egg_status(state, msg),
        -117 => handle_mabu_egg_or_misc(state, msg),
        -115 => handle_event_progress_bar(state, msg),
        -106 => handle_item_time(state, msg),
        -73 => handle_hide_npc(state, msg),
        -127 => handle_lucky_spin_result(state, msg),
        65 => handle_text_time(state, msg),
        111 => handle_detailed_stats(state, msg),
        _ => Ok(()),
    };

    if let Err(err) = result {
        state.push_log(format!("Lỗi đọc gói cmd {}: {err}", msg.command));
        if msg.command == -74 {
            crate::resources::failed(
                state,
                net,
                "Không tải được dữ liệu res hoặc bộ nhớ đệm bị lỗi. Vui lòng thử lại.",
            );
        } else if matches!(msg.command, -24 | -28) && state.transition.receiving {
            net.close();
            crate::login::connection_failed(
                state,
                "Dữ liệu bản đồ chưa đầy đủ. Vui lòng kết nối lại.",
            );
            state.pending_map_info = None;
            crate::map_transition::finish(state);
        }
    }
}

/// Standard NRO `Service.HideNpc(npcId, isHide)` (`cmd -73`):
/// `[npc_id: u8, visible: u8]` where `0` hides (`status = 15`) and non-zero shows (`status = 1`).
fn handle_hide_npc(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let npc_id = r.read_u8()?;
    let visible = r.read_u8()?;
    let hidden = visible == 0;
    let mut hidden_indices = Vec::new();
    for npc in &mut state.map.npcs {
        if npc.template_id == npc_id {
            npc.status = if hidden { 15 } else { 1 };
            if hidden {
                hidden_indices.push(npc.index);
            }
        }
    }
    if let Some(selected) = state.target.npc_index
        && hidden_indices.contains(&selected)
    {
        state.target.npc_index = None;
    }
    Ok(())
}

/// Standard NRO Lucky Spin result (`cmd -127`): acknowledges rolled reward icons cleanly.
fn handle_lucky_spin_result(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let sub = r.read_u8()?;
    if sub == 1 && r.remaining() > 0 {
        let count = usize::from(r.read_u8()?);
        let mut icons = Vec::with_capacity(count);
        for _ in 0..count {
            if r.remaining() < 2 {
                break;
            }
            icons.push(r.read_i16()?);
        }
        state.push_log(format!("Vòng quay may mắn trả về {} phần thưởng.", icons.len()));
    }
    Ok(())
}

fn handle_not_login(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let sub = r.read_i8()?;
    if sub == 2 {
        state.server_list_line = r.read_utf()?;
        state.push_log("Đã cập nhật danh sách máy chủ.");
    }
    Ok(())
}

fn handle_not_map(
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    msg: &Message,
) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let sub = r.read_u8()?;
    match sub {
        4 => {
            let _vs_data = r.read_u8()?;
            let vs_map = r.read_u8()?;
            let _vs_skill = r.read_u8()?;
            let _vs_item = r.read_u8()?;
            let _ = r.read_u8()?;
            if r.remaining() > 0 {
                let count = usize::from(r.read_u8()?);
                state.caption_powers.clear();
                for _ in 0..count {
                    state.caption_powers.push(r.read_i64()?);
                }
            }
            state.screen = ScreenMode::Loading;
            assets.map_version = vs_map;
            state.bootstrap.got_versions = true;
            state.bootstrap.need_data = true;
            state.bootstrap.need_map = true;
            state.bootstrap.need_skill = true;
            state.bootstrap.need_item = true;
            state.bootstrap.sent_client_ok = false;

            if state.bootstrap.need_data {
                net.send(build_update_data());
            }
            if state.bootstrap.need_map {
                net.send(build_update_map());
            }
            if state.bootstrap.need_skill {
                net.send(build_update_skill());
            }
            if state.bootstrap.need_item {
                net.send(build_update_item());
            }
            maybe_send_client_ok(state, net);
        }
        6 => {
            let _vc_map = r.read_u8()?;
            let map_count = usize::from(r.read_u8()?);
            state.map_names.clear();
            for _ in 0..map_count {
                state.map_names.push(r.read_utf()?);
            }
            let npc_count = usize::from(r.read_u8()?);
            state.npc_templates.clear();
            for id in 0..npc_count {
                let name = r.read_utf()?;
                let head = r.read_i16()?;
                let body = r.read_i16()?;
                let leg = r.read_i16()?;
                let menu_len = usize::from(r.read_u8()?);
                for _ in 0..menu_len {
                    let sub_len = usize::from(r.read_u8()?);
                    for _ in 0..sub_len {
                        let _ = r.read_utf()?;
                    }
                }
                state.npc_templates.push(NpcTemplate {
                    id: u8::try_from(id).unwrap_or(0),
                    name,
                    head,
                    body,
                    leg,
                });
            }
            let mob_count = usize::from(r.read_u8()?);
            state.mob_templates.clear();
            for id in 0..mob_count {
                let mob_type = r.read_i8()?;
                let name = r.read_utf()?;
                let max_hp = i64::from(r.read_i32()?);
                let range_move = r.read_u8()?;
                let speed = r.read_u8()?;
                let dart_type = r.read_i8()?;
                state.mob_templates.push(MobTemplate {
                    id: u8::try_from(id).unwrap_or(0),
                    mob_type,
                    name,
                    max_hp,
                    range_move,
                    speed,
                    dart_type,
                });
            }
            state.bootstrap.need_map = false;
            state.push_log(format!(
                "Đã tải {} bản đồ, {} NPC, {} loại quái",
                state.map_names.len(),
                state.npc_templates.len(),
                state.mob_templates.len()
            ));
            maybe_send_client_ok(state, net);
        }
        7 => {
            let _vc_skill = r.read_u8()?;
            let option_count = usize::from(r.read_u8()?);
            for _ in 0..option_count {
                let _ = r.read_utf()?;
            }
            let class_count = usize::from(r.read_u8()?);
            state.skill_templates.clear();
            state.skill_levels_by_id.clear();
            for class_id in 0..class_count {
                let _class_name = r.read_utf()?;
                let skill_count = usize::from(r.read_u8()?);
                for order in 0..skill_count {
                    let id = i16::from(r.read_u8()?);
                    let name = r.read_utf()?;
                    let max_point = r.read_i8()?;
                    let mana_use_type = r.read_i8()?;
                    let skill_type = r.read_i8()?;
                    let icon_id = r.read_i16()?;
                    let damage_info = r.read_utf()?;
                    let description = r.read_utf()?;
                    let level_count = usize::from(r.read_u8()?);
                    let mut levels = Vec::with_capacity(level_count);
                    for _ in 0..level_count {
                        let lvl = SkillLevelInfo {
                            skill_id: r.read_i16()?,
                            point: r.read_u8()?,
                            power_required: r.read_i64()?,
                            mana_use: r.read_i16()?,
                            cooldown_ms: r.read_i32()?,
                            dx: r.read_i16()?,
                            dy: r.read_i16()?,
                            max_fight: r.read_u8()?,
                            damage: r.read_i16()?,
                            price: r.read_i16()?,
                            more_info: r.read_utf()?,
                        };
                        state
                            .skill_levels_by_id
                            .insert(lvl.skill_id, (id, name.clone(), icon_id, lvl.clone()));
                        levels.push(lvl);
                    }
                    state.skill_templates.insert(
                        (u8::try_from(class_id).unwrap_or(0), id),
                        SkillTemplate {
                            class_id: u8::try_from(class_id).unwrap_or(0),
                            order,
                            id,
                            name,
                            max_point,
                            mana_use_type,
                            skill_type,
                            icon_id,
                            damage_info,
                            description,
                            levels,
                        },
                    );
                }
            }
            state.bootstrap.need_skill = false;
            state.push_log(format!(
                "Đã tải {} kỹ năng ({} cấp độ)",
                state.skill_templates.len(),
                state.skill_levels_by_id.len()
            ));
            maybe_send_client_ok(state, net);
        }
        8 => {
            let _vc_item = r.read_u8()?;
            let mode = r.read_u8()?;
            match mode {
                0 => {
                    let first_count = usize::from(r.read_u8()?);
                    let count = if first_count == 0 && r.remaining() >= 2 {
                        usize::from(r.read_u16()?)
                    } else {
                        first_count
                    };
                    state.item_option_templates.clear();
                    for idx in 0..count {
                        state.item_option_templates.push(ItemOptionTemplate {
                            id: u16::try_from(idx).unwrap_or(0),
                            name: r.read_utf()?,
                            option_type: r.read_i8()?,
                        });
                    }
                }
                1 => {
                    let end = usize::from(r.read_u16()?);
                    for id in 0..end {
                        let tpl = read_item_template(&mut r, i16::try_from(id).unwrap_or(0))?;
                        state.item_templates.insert(tpl.id, tpl);
                    }
                }
                2 => {
                    let start = usize::from(r.read_u16()?);
                    let end = usize::from(r.read_u16()?);
                    for id in start..end {
                        let tpl = read_item_template(&mut r, i16::try_from(id).unwrap_or(0))?;
                        state.item_templates.insert(tpl.id, tpl);
                    }
                    state.bootstrap.need_item = false;
                    state
                        .player
                        .sync_parts_from_equipment(&state.item_templates);
                    state.push_log(format!("Đã tải {} vật phẩm", state.item_templates.len()));
                    maybe_send_client_ok(state, net);
                }
                100 => {
                    let set_count = usize::from(r.read_u16()?);
                    for _ in 0..set_count {
                        let frame_count = usize::from(r.read_u8()?);
                        for _ in 0..frame_count {
                            let _ = r.read_i16()?;
                        }
                    }
                }
                _ => {}
            }
        }
        10 => {
            if state.pending_map_info.is_none() {
                return Ok(());
            }
            let grid_bytes = r.read_remaining();
            state.map.apply_tile_grid(grid_bytes, &state.tile_sets)?;
            assets.store_map_grid(state.map.map_id, grid_bytes);
            if let Some(pending) = state.pending_map_info.take() {
                let mut pending_reader = MessageReader::new(&pending);
                parse_map_info_after_header(state, assets, net, &mut pending_reader)?;
            }
        }
        35 => {
            let info = r.read_utf()?;
            state.push_log(info);
        }
        _ => {}
    }
    Ok(())
}

fn read_item_template(r: &mut MessageReader<'_>, id: i16) -> Result<ItemTemplate, ProtocolError> {
    Ok(ItemTemplate {
        id,
        item_type: r.read_i8()?,
        gender: r.read_i8()?,
        name: r.read_utf()?,
        description: r.read_utf()?,
        level: r.read_i8()?,
        power_required: r.read_i32()?,
        icon_id: r.read_i16()?,
        part: r.read_i16()?,
        is_up_to_up: r.read_bool()?,
    })
}

fn maybe_send_client_ok(state: &mut GameState, net: &mut NetworkSession) {
    if state.bootstrap.is_ready_for_client_ok() {
        state.bootstrap.sent_client_ok = true;
        state.push_log("Đã đồng bộ dữ liệu, đang vào bản đồ...");
        net.send(build_client_ok());
    }
}
fn handle_update_data(
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    msg: &Message,
) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let _vc_data = r.read_u8()?;
    let dart = read_sized_blob(&mut r)?;
    let arrow = read_sized_blob(&mut r)?;
    let effect = read_sized_blob(&mut r)?;
    let image = read_sized_blob(&mut r)?;
    let part = read_sized_blob(&mut r)?;
    let skill = read_sized_blob(&mut r)?;
    assets.ingest_update_data_sections(dart, arrow, effect, image, part, skill)?;
    state.skills = assets.skills.clone();
    state.darts_info = assets.darts.clone();
    state.arrows_info = assets.arrows.clone();
    state.effects_info = assets.effects.clone();
    state.bootstrap.need_data = false;
    state.push_log(format!(
        "Đã nạp dữ liệu: {} part, {} small image, {} skill, {} effect",
        assets.parts.len(),
        assets.small_regions.len(),
        assets.skills.len(),
        assets.effects.len()
    ));
    maybe_send_client_ok(state, net);
    Ok(())
}

fn read_sized_blob<'a>(r: &mut MessageReader<'a>) -> Result<&'a [u8], ProtocolError> {
    let raw_len = r.read_i32()?;
    let len = usize::try_from(raw_len)
        .map_err(|_| ProtocolError::InvalidFrame("negative sized blob length"))?;
    let rem = r.read_remaining();
    let Some((slice, tail)) = rem.split_at_checked(len) else {
        return Err(ProtocolError::UnexpectedEof {
            needed: len,
            remaining: rem.len(),
        });
    };
    *r = MessageReader::new(tail);
    Ok(slice)
}

fn handle_asset_versions(assets: &mut AssetStore, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let count = usize::from(reader.read_u16()?);
    let bytes = reader.read_remaining();
    if bytes.len() != count {
        return Err(ProtocolError::InvalidFrame("invalid asset version table"));
    }
    assets.set_asset_versions(msg.command == -93, bytes.to_vec());
    Ok(())
}

fn handle_call_dragon(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let action = reader.read_u8()?;
    let now = crate::clock::Instant::now();
    if action == 0 {
        let map_id = reader.read_i16()?;
        let zone_id = reader.read_i16()?;
        let summoner_id = reader.read_i32()?;
        let rx = reader.read_i16()?;
        let ry = reader.read_i16()?;
        let dragon_kind = reader.read_u8().unwrap_or(0);
        let summoner_name = reader.read_utf().unwrap_or_default();
        state.shenron = Some(crate::state::ShenronState {
            map_id,
            zone_id,
            summoner_id,
            summoner_name,
            rx: f32::from(rx),
            ry: f32::from(ry),
            dragon_kind,
            started_at: now,
            departing_at: None,
        });
    } else if let Some(shenron) = &mut state.shenron {
        if shenron.departing_at.is_none() {
            shenron.departing_at = Some(now);
        }
    }
    Ok(())
}

fn handle_tile_set_info(
    state: &mut GameState,
    assets: &AssetStore,
    msg: &Message,
) -> Result<(), ProtocolError> {
    state.tile_sets = parse_tile_set_info(&msg.payload)?;
    let _ = crate::web_fs::write(assets.cache_dir.join("tile_set_info"), &msg.payload);
    state.map.recompute_tile_types(&state.tile_sets);
    Ok(())
}

fn handle_bg_item_defs(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let count = usize::from(r.read_u16()?);
    state.bg_item_defs.clear();
    for id in 0..count {
        let image_id = r.read_i16()?;
        let layer = r.read_i8()?;
        let dx = r.read_i16()?;
        let dy = r.read_i16()?;
        let extra = usize::from(r.read_u8()?);
        for _ in 0..extra {
            let _ = r.read_u8()?;
            let _ = r.read_u8()?;
        }
        state.bg_item_defs.push(BgItemDef {
            id,
            image_id,
            layer,
            dx,
            dy,
        });
    }
    Ok(())
}

fn handle_bg_item_template(assets: &mut AssetStore, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let id = r.read_i16()?;
    let len = usize::try_from(r.read_i32()?)
        .map_err(|_| ProtocolError::InvalidFrame("negative bg item length"))?;
    let bytes = r.read_remaining();
    if bytes.len() >= len {
        assets.store_bg_item_bytes(id, &bytes[..len]);
    }
    Ok(())
}

fn handle_icon_template(assets: &mut AssetStore, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let id = r.read_i32()?;
    let len = usize::try_from(r.read_i32()?)
        .map_err(|_| ProtocolError::InvalidFrame("negative icon length"))?;
    let tail = r.read_remaining();
    if id < 0 || (tail.len() != len && tail.len() != len + 1) {
        return Err(ProtocolError::InvalidFrame("invalid icon response"));
    }
    let bytes = &tail[..len];
    let actual_zoom = if tail.len() == len + 1 {
        let zoom = tail[len];
        if !(1..=4).contains(&zoom) {
            return Err(ProtocolError::InvalidFrame("invalid icon zoom"));
        }
        zoom
    } else {
        assets.zoom_level
    };
    if image::load_from_memory(bytes).is_err() {
        return Err(ProtocolError::InvalidFrame("invalid icon response"));
    }
    assets.store_icon_bytes_with_zoom(id, bytes, actual_zoom);
    Ok(())
}

fn handle_caption_levels(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let count = usize::from(r.read_u8()?);
    state.caption_names.clear();
    state.caption_names.reserve(count);
    for _ in 0..count {
        state.caption_names.push(r.read_utf()?);
    }
    Ok(())
}

fn handle_player_stats(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    state.player.hp_base = r.read_i64()?;
    state.player.mp_base = r.read_i64()?;
    state.player.damage_base = r.read_i64()?;
    state.player.max_hp = r.read_i64()?;
    state.player.max_mp = r.read_i64()?;
    state.player.hp = r.read_i64()?;
    state.player.mp = r.read_i64()?;
    state.player.speed = r.read_i8()?;
    state.player.potential_gains = [r.read_u8()?, r.read_u8()?, r.read_u8()?];
    state.player.damage = r.read_i64()?;
    state.player.defense = r.read_i64()?;
    state.player.critical = r.read_i8()?;
    state.player.potential = r.read_i64()?;
    state.player.damage_point_cost = r.read_i16()?;
    state.player.def_base = r.read_i64()?;
    state.player.crit_base = r.read_i8()?;
    Ok(())
}

fn handle_intrinsic_info(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    match reader.read_u8()? {
        0 => {
            state.player.intrinsic_icon = reader.read_i16()?;
            state.player.intrinsic_description = reader.read_utf()?;
        }
        1 if state.active_panel == ActivePanel::Skills => {
            let _kind = reader.read_u8()?;
            let mut sections = vec![reader.read_utf()?];
            for _ in 0..reader.read_u8()? {
                let _icon = reader.read_i16()?;
                sections.push(reader.read_utf()?);
            }
            state.npc_dialog = Some(NpcDialog {
                npc_id: crate::state::INTRINSIC_DIALOG_NPC_ID,
                avatar: None,
                say: sections.join("\n\n"),
                ..Default::default()
            });
        }
        _ => {}
    }
    Ok(())
}

fn handle_subcommand(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let sub = r.read_u8()?;
    match sub {
        0 => handle_player_data_sub0(state, &mut r)?,
        1 => {
            state.player.class_id = r.read_i8()?;
            state.player.potential = r.read_i64()?;
        }
        2 => {
            let count = usize::from(r.read_u8()?);
            state.player.skills.clear();
            for _ in 0..count {
                let skill_id = r.read_i16()?;
                push_learned_skill(state, skill_id);
            }
            if state.player.skills.is_empty() {
                state.player.selected_skill = 0;
            } else {
                state.player.selected_skill = state
                    .player
                    .selected_skill
                    .min(state.player.skills.len() - 1);
            }
        }
        4 => {
            let new_gold = r.read_i64()?;
            apply_synced_gold(state, new_gold);
            state.player.gems = r.read_i64()?;
            state.player.hp = r.read_i64()?;
            state.player.mp = r.read_i64()?;
            state.player.ruby = r.read_i64()?;
        }
        5 => {
            state.player.hp = r.read_i64()?;
        }
        6 => {
            state.player.mp = r.read_i64()?;
        }
        7 => {
            let id = r.read_i32()?;
            let hp = r.read_i64()?;
            let max_hp = r.read_i64()?;
            if let Some(p) = state.remote_players.get_mut(&id) {
                p.hp = hp;
                p.max_hp = max_hp;
            }
        }
        8 => {
            let id = r.read_i32()?;
            let speed = r.read_u8()?;
            let clamped = i8::try_from(speed).unwrap_or(6);
            if id == state.player.id {
                state.player.speed = clamped;
            } else if let Some(p) = state.remote_players.get_mut(&id) {
                p.speed = clamped;
            }
        }
        14 => {
            let id = r.read_i32()?;
            let hp = r.read_i64()?;
            let reason = r.read_i8()?;
            let max_hp = r.read_i64()?;
            if id == state.player.id {
                state.player.hp = hp;
                state.player.max_hp = max_hp;
                if reason == 1 {
                    state.push_log("Đã ăn Đậu thần hồi phục HP/KI");
                }
            } else if let Some(p) = state.remote_players.get_mut(&id) {
                p.hp = hp;
                p.max_hp = max_hp;
            }
        }
        15 => {
            let id = r.read_i32()?;
            let hp = r.read_i64()?;
            let mp = r.read_i64()?;
            let x = r.read_i16()?;
            let y = r.read_i16()?;
            if id == state.player.id {
                state.player.hp = hp;
                state.player.mp = mp;
                state.player.x = x;
                state.player.y = y;
                state.player.motion.reset(x, y, false);
                state.camera = Default::default();
                state.player.last_sent_x = x;
                state.player.last_sent_y = y;
                state.player.dead = false;
                state.dead_menu_open = false;
                state.player.death_flight = None;
                state.player.status_effects = Default::default();
                state.player.attack_state = None;
                state.player.pending_hit = None;
                state.player.is_injure = 0;
                state.player.visuals.clear_actions();
            } else if let Some(p) = state.remote_players.get_mut(&id) {
                p.hp = hp;
                p.x = x;
                p.y = y;
                p.target_x = x;
                p.target_y = y;
                p.dead = false;
                p.death_flight = None;
                p.status_effects = Default::default();
                p.attack_state = None;
                p.pending_hit = None;
                p.is_injure = 0;
                p.visuals.clear_actions();
                p.movement = Default::default();
                p.status_me = 1;
                p.cf = 0;
            }
        }
        35 => {
            let id = r.read_i32()?;
            let pk = r.read_i8()?;
            if id == state.player.id {
                state.player.pk_type = pk;
            } else if let Some(p) = state.remote_players.get_mut(&id) {
                p.pk_type = pk;
            }
        }
        23 | 62 => {
            let skill_id = r.read_i16()?;
            if sub == 62 && r.remaining() > 0 && r.read_i8()? == 0 {
                let cur_exp = r.read_u16()?;
                if let Some(skill) = state
                    .player
                    .skills
                    .iter_mut()
                    .find(|skill| skill.skill_id == skill_id)
                {
                    skill.cur_exp = cur_exp.min(1000);
                }
            } else {
                push_learned_skill(state, skill_id);
            }
        }
        61 => {
            let name = r.read_utf()?;
            let length = usize::try_from(r.read_i32()?)
                .map_err(|_| ProtocolError::InvalidFrame("negative shortcut length"))?;
            if length > r.remaining() {
                return Err(ProtocolError::InvalidFrame("invalid shortcut length"));
            }
            let mut shortcuts = [None; crate::state::SKILL_SHORTCUT_COUNT];
            for index in 0..length {
                let template_id = r.read_i8()?;
                if let Some(shortcut) = shortcuts.get_mut(index) {
                    *shortcut = (template_id >= 0).then_some(i16::from(template_id));
                }
            }
            if name == "KSkill" {
                state.player.skill_shortcuts = (length != 0).then_some(shortcuts);
            }
        }
        _ => {}
    }
    Ok(())
}

fn push_learned_skill(state: &mut GameState, skill_id: i16) {
    if let Some((template_id, name, icon_id, lvl)) =
        state.skill_levels_by_id.get(&skill_id).cloned()
    {
        if let Some(existing) = state
            .player
            .skills
            .iter_mut()
            .find(|s| s.template_id == template_id)
        {
            existing.skill_id = skill_id;
            existing.point = lvl.point;
            existing.cooldown_ms = u64::try_from(lvl.cooldown_ms.max(200)).unwrap_or(500);
            existing.mana_use = lvl.mana_use;
            existing.dx = lvl.dx;
            existing.dy = lvl.dy;
            return;
        }
        state.player.skills.push(LearnedSkill {
            skill_id,
            template_id,
            name,
            point: lvl.point,
            cur_exp: 0,
            icon_id,
            cooldown_ms: u64::try_from(lvl.cooldown_ms.max(200)).unwrap_or(500),
            mana_use: lvl.mana_use,
            dx: lvl.dx,
            dy: lvl.dy,
            last_used: None,
        });
    } else {
        state.player.skills.push(LearnedSkill {
            skill_id,
            template_id: skill_id,
            name: format!("Skill #{skill_id}"),
            point: 1,
            cur_exp: 0,
            icon_id: 0,
            cooldown_ms: 500,
            mana_use: 0,
            dx: 60,
            dy: 40,
            last_used: None,
        });
    }
}

fn handle_player_data_sub0(
    state: &mut GameState,
    r: &mut MessageReader<'_>,
) -> Result<(), ProtocolError> {
    state.player.skill_shortcuts = None;
    state.player.visuals = Default::default();
    state.player.dead = false;
    state.player.death_flight = None;
    state.player.status_effects = Default::default();
    state.player.chat = None;
    state.player.flag = 0;
    state.player.clan_id = -1;
    state.player.selected_skill = 0;
    state.dead_menu_open = false;
    state.item_times.clear();
    state.text_times.clear();
    state.player.id = r.read_i32()?;
    state.player.task_id = r.read_u8()?;
    state.player.gender = r.read_i8()?;
    state.player.head = r.read_i16()?;
    state.player.name = r.read_utf()?;
    state.player.pk = r.read_i8()?;
    state.player.pk_type = r.read_i8()?;
    state.player.power = r.read_i64()?;
    let _eff_hp = r.read_i16()?;
    let _eff_mp = r.read_i16()?;
    state.player.class_id = r.read_i8()?;
    let skill_count = usize::from(r.read_u8()?);
    state.player.skills.clear();
    for _ in 0..skill_count {
        let skill_id = r.read_i16()?;
        push_learned_skill(state, skill_id);
    }
    state.player.gold = r.read_i64()?;
    state.player.gold_synced = true;
    state.player.ruby = r.read_i64()?;
    state.player.gems = r.read_i64()?;

    state.player.equipment = read_item_container(r)?;
    state.player.inventory = read_item_container(r)?;
    state.mod_config.discard_picked_sets.clear();
    state.player.box_items = read_item_container(r)?;
    state
        .player
        .sync_parts_from_equipment(&state.item_templates);
    if r.remaining() >= 2 {
        let avatars = r.read_u16()?;
        let cap = usize::from(avatars).min(r.remaining() / 4);
        let mut head_avatars = std::collections::HashMap::with_capacity(cap);
        for _ in 0..avatars {
            let head = r.read_i16()?;
            let avatar = r.read_i16()?;
            head_avatars.insert(head, avatar);
        }
        state.head_avatars = head_avatars;
        state.info_guide_sprites = [r.read_i16()?, r.read_i16()?, r.read_i16()?];
        state.player.visuals.is_fused = r.read_u8()? == 1;
        let _ = r.read_i32()?;
        let _ = r.read_u8()?;
        if r.remaining() >= 3 {
            state.player.visuals.aura = r.read_i16()?;
            state.player.visuals.set_effect = r.read_i8()?;
            if r.remaining() >= 2 {
                state.player.visuals.hat = r.read_i16()?;
            }
        }
    }
    crate::map_transition::refresh_waypoints(state);
    state.screen = ScreenMode::Game;
    Ok(())
}

fn read_item_container(r: &mut MessageReader<'_>) -> Result<Vec<Option<ItemEntry>>, ProtocolError> {
    let count = usize::from(r.read_u8()?);
    let mut slots = Vec::with_capacity(count);
    for slot in 0..count {
        let template_id = r.read_i16()?;
        if template_id == -1 {
            slots.push(None);
            continue;
        }
        let quantity = r.read_i64()?;
        let info = r.read_utf()?;
        let content = r.read_utf()?;
        let opt_count = usize::from(r.read_u8()?);
        let mut options = Vec::with_capacity(opt_count);
        for _ in 0..opt_count {
            options.push(ItemOptionValue {
                option_id: read_option_id(r)?,
                param: r.read_u16()?,
            });
        }
        slots.push(Some(ItemEntry {
            slot,
            template_id,
            quantity,
            info,
            content,
            options,
        }));
    }
    Ok(slots)
}
fn handle_map_info(
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    msg: &Message,
) -> Result<(), ProtocolError> {
    crate::map_transition::begin_receiving(state);
    let mut r = msg.reader();
    let map_id = i32::from(r.read_u8()?);
    let planet_id = r.read_i8()?;
    let tile_id = u8::try_from(r.read_i8()?.max(0)).unwrap_or(1);
    let bg_id = r.read_i8()?;
    let map_type = r.read_i8()?;
    let map_name = r.read_utf()?;
    let zone_id = r.read_i8()?;

    state.map.map_id = map_id;
    state.map.planet_id = planet_id;
    state.map.tile_id = tile_id;
    state.map.bg_id = bg_id;
    state.map.map_type = map_type;
    state.map.map_name = map_name;
    state.map.zone_id = zone_id;

    if state.tile_sets.is_empty() {
        if let Some(bytes) = assets.load_local_tile_set_info() {
            if let Ok(sets) = parse_tile_set_info(&bytes) {
                state.tile_sets = sets;
            }
        }
    }

    if let Some(grid_bytes) = assets.load_local_tile_map_data(map_id)
        && state
            .map
            .apply_tile_grid(&grid_bytes, &state.tile_sets)
            .is_ok()
    {
        parse_map_info_after_header(state, assets, net, &mut r)?;
    } else {
        state.pending_map_info = Some(r.read_remaining().to_vec());
        net.send(build_request_map_template(
            u8::try_from(map_id).unwrap_or(0),
        ));
    }
    Ok(())
}

fn parse_map_info_after_header(
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    r: &mut MessageReader<'_>,
) -> Result<(), ProtocolError> {
    let px = r.read_i16()?;
    let py = r.read_i16()?;
    state.player.x = px;
    state.player.y = py;
    state.player.last_sent_x = px;
    state.player.last_sent_y = py;
    state.player.motion.reset(px, py, false);
    if crate::map_transition::is_air_map(state.map.map_id)
        && state.map.pixel_height() > 240
        && i32::from(py) >= state.map.pixel_height() - 100
    {
        state.player.motion.start_air_map_fly_up();
    }
    state.camera = Default::default();
    if state.trade.partner_id.is_some() || state.trade.pending_invite_from.is_some() {
        crate::trade::cancel(state, net);
    }
    state.active_panel = ActivePanel::None;
    state.chat_input_open = false;

    let wp_count = usize::from(r.read_u8()?);
    state.map.waypoints.clear();
    state.map.received_waypoints.clear();
    for _ in 0..wp_count {
        let waypoint = Waypoint {
            min_x: r.read_i16()?,
            min_y: r.read_i16()?,
            max_x: r.read_i16()?,
            max_y: r.read_i16()?,
            is_enter: r.read_bool()?,
            is_offline: r.read_bool()?,
            name: r.read_utf()?,
        };
        state.map.received_waypoints.push(waypoint);
    }
    crate::map_transition::refresh_waypoints(state);

    let mob_count = usize::from(r.read_u8()?);
    state.map.mobs.clear();
    for idx in 0..mob_count {
        let conditions = crate::state::MobConditions {
            disabled: r.read_bool()?,
            immobile: r.read_bool()?,
            fire: r.read_bool()?,
            ice: r.read_bool()?,
            wind: r.read_bool()?,
        };
        let template_id = r.read_u8()?;
        let sys = r.read_u8()?;
        let hp = r.read_i64()?;
        let level = r.read_i8()?;
        let max_hp = r.read_i64()?;
        let x = r.read_i16()?;
        let y = r.read_i16()?;
        let status = r.read_u8()?;
        let level_boss = r.read_u8()?;
        let is_boss = r.read_bool()?;
        let scripted_boss = is_boss || matches!(template_id, 70..=72);
        let x = if scripted_boss {
            x.saturating_add(20)
        } else {
            x
        };
        let status = if scripted_boss { 2 } else { status };
        state.map.mobs.push(MobEntity {
            index: u8::try_from(idx).unwrap_or(0),
            template_id,
            level,
            hp,
            max_hp,
            x,
            y,
            status,
            sys,
            level_boss,
            is_boss,
            boss: is_boss.then(|| crate::boss::BossControl::new(x, y)),
            legacy_boss: (!is_boss)
                .then(|| crate::legacy_boss::LegacyBoss::new(template_id, sys, x, y))
                .flatten(),
            last_damage: None,
            x_first: x,
            y_first: y,
            dir: 1,
            dir_v: 1,
            p1: 0,
            p2: 0,
            p3: 0,
            tick: 0,
            frame: 0,
            time_status: 0,
            force_wait: 0,
            target_char_id: None,
            target_mob_index: None,
            target_summon_id: None,
            attack_dame: 0,
            attack_dame_mp: 0,
            is_busy_attack: false,
            injure_then_die: false,
            conditions,
            status_effects: Default::default(),
            hit_flash_ticks: 0,
            time_last_die: None,
            count_die: 0,
        });
    }

    let _unused_zero = r.read_u8()?;
    let npc_count = usize::from(r.read_u8()?);
    state.map.npcs.clear();
    for index in 0..npc_count {
        let status = r.read_u8()?;
        let x = r.read_i16()?;
        let y = r.read_i16()?;
        let template_id = r.read_u8()?;
        let avatar = r.read_i16()?;
        if NpcEntity::visible_after_map_load(template_id, state.task.as_ref()) {
            state.map.npcs.push(NpcEntity {
                index,
                status,
                x,
                y: if template_id == 4 {
                    y
                } else {
                    y.saturating_add(3)
                },
                template_id,
                avatar,
            });
        }
    }

    let item_count = usize::from(r.read_u8()?);
    for _ in 0..item_count {
        let item_map_id = r.read_i16()?;
        let template_id = r.read_i16()?;
        let x = r.read_i16()?;
        let y = r.read_i16()?;
        let owner_id = r.read_i32()?;
        if owner_id == -2 && r.remaining() >= 2 {
            let _ = r.read_i16()?;
        }
        upsert_map_item(
            state,
            MapItemEntity {
                item_map_id,
                template_id,
                x,
                y,
                owner_id,
                pick_attempts: 0,
            },
        );
    }

    state.map.bg_items.clear();
    if r.remaining() >= 2 {
        let bg_count = usize::from(r.read_u16()?);
        for index in 0..bg_count {
            if r.remaining() < 6 {
                break;
            }
            let def_id = r.read_i16()?;
            let tx = i32::from(r.read_i16()?);
            let ty = i32::from(r.read_i16()?);
            if let Some(def) = state
                .bg_item_defs
                .get(usize::try_from(def_id).unwrap_or(usize::MAX))
            {
                if !assets.has_bg_item_file(def.image_id)
                    && !assets.requested_bg_items.contains(&def.image_id)
                {
                    assets.requested_bg_items.insert(def.image_id);
                    net.send(build_request_bg_template(def.image_id));
                }
                // Match C# `Controller.cs:5079-5086` + `TileMap.isExistMoreOne`:
                // flip alternating duplicates when >2 copies of the same `def_id` are already placed,
                // except on map 45 (Thần Điện) or excluded IDs/maps.
                let exist_more_one = !matches!(def_id, 156 | 330 | 345 | 334)
                    && !matches!(state.map.map_id, 54..=59 | 103)
                    && state
                        .map
                        .bg_items
                        .iter()
                        .filter(|existing| existing.def_id == def_id)
                        .count()
                        > 2;
                let trans = if exist_more_one && state.map.map_id != 45 && index % 2 != 0 {
                    2
                } else {
                    0
                };
                state.map.bg_items.push(PlacedBgItem {
                    def_id,
                    image_id: def.image_id,
                    layer: def.layer,
                    x: tx * TILE_SIZE,
                    y: ty * TILE_SIZE,
                    dx: def.dx,
                    dy: def.dy,
                    trans,
                });
            }
        }
    }
    if r.remaining() >= 2 {
        let eff_count = usize::from(r.read_u16()?);
        for _ in 0..eff_count {
            if r.remaining() < 4 {
                break;
            }
            let _key = r.read_utf()?;
            let _val = r.read_utf()?;
        }
    }
    if r.remaining() >= 1 {
        state.map.bg_type = r.read_i8()?;
    }
    let transport = if r.remaining() > 0 { r.read_u8()? } else { 0 };
    state.map.is_map_double = if r.remaining() > 0 {
        r.read_i8()? != 0
    } else {
        false
    };
    crate::map_transition::finish(state);
    state.screen = ScreenMode::Game;
    crate::transport::arrive(state, state.player.id, transport);
    state.push_log(format!(
        "Vào {} (ID {}) - Khu {} [{}x{}]",
        state.map.map_name, state.map.map_id, state.map.zone_id, state.map.tmw, state.map.tmh
    ));
    net.send(build_finish_load_map());
    if state.map.npcs.iter().any(|npc| npc.template_id == 4) {
        net.send(crate::protocol::build_magic_tree(2));
    }
    Ok(())
}

fn handle_notice(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let text = r.read_utf()?;
    crate::crystal_forge::notice(state, &text);
    crate::bo_mong::on_server_notice(state, &text);
    crate::advanced_utils::on_server_notice(state, &text);
    crate::auto_items::on_server_notice(state, &text);
    if state.screen == ScreenMode::Game && crate::stat_upgrade::rejected(state, &text) {
        return Ok(());
    }
    if state.map.is_loading && state.transition.started_at.is_some() && !state.transition.receiving
    {
        crate::map_transition::rejected(state);
        state.modal_notice = Some(text.clone());
    }
    if state
        .transport
        .time_transport
        .as_ref()
        .is_some_and(|tt| tt.sent_complete)
    {
        state.transport.cancel_time_transport(state.player.id);
    }
    state.push_log(text.clone());
    if msg.command == -26 || crate::login::looks_like_disconnect_notice(&text) {
        crate::login::record_server_disconnect_notice(state, &text);
    }
    if msg.command == -26 || state.screen != ScreenMode::Game {
        state.login.finish();
        state.login.creating_character = false;
        state.modal_notice = Some(text);
    } else if !is_suppressed_pickup_notice(&text) {
        state.push_info_toast(text);
    }
    Ok(())
}

/// Port of C# `Controller.cs:3943-3972` (`case -3:` — Tiềm năng & Sức mạnh gain + green FlyText).
fn handle_add_tnsm(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let kind = r.read_i8()?;
    let delta = if r.remaining() >= 8 {
        r.read_i64()?
    } else {
        i64::from(r.read_i32()?)
    };
    match kind {
        0 => {
            state.player.power = state.player.power.saturating_add(delta);
            if delta > 0 {
                state.farm_stats.power_gained =
                    state.farm_stats.power_gained.saturating_add(delta);
            }
        }
        1 => state.player.potential = state.player.potential.saturating_add(delta),
        2 => {
            state.player.power = state.player.power.saturating_add(delta);
            state.player.potential = state.player.potential.saturating_add(delta);
            if delta > 0 {
                state.farm_stats.power_gained =
                    state.farm_stats.power_gained.saturating_add(delta);
            }
        }
        _ => {}
    }
    if delta != 0 && state.player.pk_type != 3 {
        let prefix = if delta > 0 { "+" } else { "" };
        let mut fly = crate::combat::FlyText::new(
            format!("{prefix}{}", format_number_vi(delta)),
            state.player.x,
            state.player.y.saturating_sub(46),
            crate::combat::FlyTextColor::Green,
        );
        fly.dy = -4;
        state.add_fly_text(fly);
    }
    Ok(())
}

/// Returns `true` when an item pickup should show the InfoMe companion notification.
/// Dragon Balls: only 1s–3s (`14..=16`) notify; 4s–7s (`17..=20`), Gold, Gems, Ruby,
/// and Xu Chill are suppressed.
pub(crate) fn should_notify_item_pickup(
    template_id: i16,
    item_type: Option<i8>,
    item_name: &str,
    info_text: &str,
) -> bool {
    if matches!(template_id, 14..=16) {
        return true;
    }
    if matches!(template_id, 17..=20 | 76 | 77 | 188..=190 | 861) {
        return false;
    }
    if matches!(item_type, Some(9 | 10 | 34)) {
        return false;
    }
    let combined = format!("{} {}", item_name.to_lowercase(), info_text.to_lowercase());
    if combined.contains("ngọc rồng 1 sao")
        || combined.contains("ngọc rồng 2 sao")
        || combined.contains("ngọc rồng 3 sao")
    {
        return true;
    }
    if combined.contains("ngọc rồng 4 sao")
        || combined.contains("ngọc rồng 5 sao")
        || combined.contains("ngọc rồng 6 sao")
        || combined.contains("ngọc rồng 7 sao")
        || combined.contains("xu chill")
        || combined.contains("xu krai")
        || combined.contains("hồng ngọc")
        || combined.contains("ngọc xanh")
        || combined.contains("vàng")
    {
        return false;
    }
    true
}

fn is_suppressed_pickup_notice(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    let is_plain_pickup =
        lower.starts_with("bạn nhận được ") || lower.starts_with("bạn vừa nhận được ");
    if !is_plain_pickup {
        return false;
    }
    if lower.contains("ngọc rồng 1 sao")
        || lower.contains("ngọc rồng 2 sao")
        || lower.contains("ngọc rồng 3 sao")
    {
        return false;
    }
    lower.contains("ngọc rồng 4 sao")
        || lower.contains("ngọc rồng 5 sao")
        || lower.contains("ngọc rồng 6 sao")
        || lower.contains("ngọc rồng 7 sao")
        || lower.contains("xu chill")
        || lower.contains("xu krai")
        || lower.contains("hồng ngọc")
        || lower.contains("ngọc xanh")
        || lower.ends_with(" vàng")
        || lower.ends_with(" ngọc")
}

/// Exact port of C# `GameScr.chatVip` (`GameScr.cs:7972-7994`) + `ShowBoss.cs` (`VuDang.bossVip`).
fn handle_chat_vip(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let raw = r.read_utf()?;
    let text = raw.strip_prefix('!').unwrap_or(&raw).trim().to_owned();
    if text.is_empty() {
        return Ok(());
    }
    state.push_log(format!("[Thông báo] {text}"));
    if state.chat_vip_queue.is_empty() {
        state.chat_vip_x = 1280.0;
    }
    if state.chat_vip_queue.len() >= 12 {
        state.chat_vip_queue.pop_front();
    }
    state.chat_vip_queue.push_back(text.clone());
    if let Some(boss) = crate::state::BossNotification::parse(&text, &state.map_names) {
        if state.boss_notifications.len() >= 5 {
            state.boss_notifications.pop_front();
        }
        state.boss_notifications.push_back(boss);
    }
    Ok(())
}

fn handle_tutorial_dialog(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let npc_id = r.read_i16()?;
    let text = r.read_utf()?;
    let avatar = if r.remaining() >= 2 {
        Some(r.read_i16()?)
    } else {
        None
    };
    let mut pages = text.split('\n').map(|page| page.trim_end_matches('\r'));
    let say = pages.next().unwrap_or_default().to_owned();
    state.push_log(text.clone());
    state.npc_dialog = Some(NpcDialog {
        npc_id,
        avatar,
        say,
        remaining_speech_pages: Some(pages.map(str::to_owned).collect()),
        ..Default::default()
    });
    state.active_panel = ActivePanel::NpcMenu;
    Ok(())
}

fn handle_open_npc(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let npc_id = r.read_i16()?;
    state.push_log(format!("Mở NPC #{npc_id}"));
    Ok(())
}

fn handle_npc_menu(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let npc_id = r.read_i16()?;
    let say = r.read_utf()?;
    let count = usize::from(r.read_u8()?);
    let mut options = Vec::with_capacity(count);
    for _ in 0..count {
        options.push(r.read_utf()?);
    }
    let avatar = if r.remaining() > 0 {
        Some(r.read_i16()?)
    } else {
        None
    };
    let dialog = NpcDialog {
        npc_id,
        avatar,
        say,
        options,
        ..Default::default()
    };
    if state.active_panel == ActivePanel::Combine && state.mod_config.advanced.upgrade.is_none()
        && state.combine.forge.on_menu(&dialog)
    {
        return Ok(());
    }
    if state.combine.forge.mode.is_some() {
        state.combine.forge.reset(String::new());
    }
    state.npc_dialog = Some(dialog);
    if !state.intrinsic_dialog_open() {
        state.active_panel = ActivePanel::NpcMenu;
    }
    Ok(())
}

#[cfg(test)]
mod npc_menu_tests {
    use super::*;
    use nro_protocol::MessageWriter;

    fn menu(avatar: Option<i16>) -> Message {
        let mut writer = MessageWriter::new();
        writer.write_i16(21);
        writer.write_utf("Ngươi tìm ta có việc gì?").unwrap();
        writer.write_u8(2);
        writer.write_utf("Nâng cấp\nVật phẩm").unwrap();
        writer.write_utf("Đóng").unwrap();
        if let Some(avatar) = avatar {
            writer.write_i16(avatar);
        }
        writer.into_message(32)
    }

    #[test]
    fn npc_speech_advances_one_server_page_at_a_time() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.active_panel = ActivePanel::Quests;
        let mut packet = MessageWriter::new();
        packet.write_i16(34);
        packet.write_utf("Đoạn một\r\nĐoạn hai\nĐoạn ba").unwrap();
        packet.write_i16(1410);
        handle_tutorial_dialog(&mut state, &packet.into_message(38)).unwrap();

        assert_eq!(state.active_panel, ActivePanel::NpcMenu);
        assert!(state.modal_notice.is_none());
        let dialog = state.npc_dialog.as_mut().unwrap();
        assert_eq!(dialog.npc_id, 34);
        assert_eq!(dialog.avatar, Some(1410));
        assert!(dialog.options.is_empty());
        assert_eq!(dialog.say, "Đoạn một");
        assert!(dialog.has_next_speech_page());
        assert!(dialog.next_speech_page());
        assert_eq!(dialog.say, "Đoạn hai");
        assert!(dialog.next_speech_page());
        assert_eq!(dialog.say, "Đoạn ba");
        assert!(!dialog.has_next_speech_page());
        assert!(!dialog.next_speech_page());
    }

    #[test]
    fn npc_menu_keeps_server_order_newlines_and_optional_portrait() {
        for avatar in [None, Some(1410)] {
            let mut state = GameState::new("offline".to_owned(), 14445);
            handle_npc_menu(&mut state, &menu(avatar)).unwrap();
            let dialog = state.npc_dialog.unwrap();
            assert_eq!(dialog.npc_id, 21);
            assert_eq!(dialog.avatar, avatar);
            assert_eq!(dialog.selected, 0);
            assert_eq!(dialog.options, ["Nâng cấp\nVật phẩm", "Đóng"]);
            assert_eq!(state.active_panel, ActivePanel::NpcMenu);
        }
    }

    #[test]
    fn intrinsic_dialog_and_list_keep_the_skills_tab_open() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.active_panel = ActivePanel::Skills;
        let mut packet = menu(None);
        let mut payload = packet.payload.to_vec();
        payload[..2].copy_from_slice(&crate::state::INTRINSIC_DIALOG_NPC_ID.to_be_bytes());
        packet = Message::new(32, payload);
        handle_npc_menu(&mut state, &packet).unwrap();
        assert!(state.intrinsic_dialog_open());
        assert_eq!(state.active_panel, ActivePanel::Skills);
        state.dismiss_npc_dialog();
        assert_eq!(state.active_panel, ActivePanel::Skills);
        assert!(state.npc_dialog.is_none());

        let mut list = MessageWriter::new();
        list.write_u8(1);
        list.write_u8(1);
        list.write_utf("Nội tại").unwrap();
        list.write_u8(1);
        list.write_i16(568);
        list.write_utf("Sức đánh tăng 10%").unwrap();
        handle_intrinsic_info(&mut state, &list.into_message(112)).unwrap();
        let dialog = state.npc_dialog.as_ref().unwrap();
        assert!(dialog.options.is_empty());
        assert!(dialog.say.contains("Sức đánh tăng 10%"));
        assert_eq!(state.active_panel, ActivePanel::Skills);
    }

    #[test]
    fn incomplete_npc_menu_does_not_replace_the_current_dialog() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        handle_npc_menu(&mut state, &menu(Some(1410))).unwrap();
        let packet = menu(None);
        for length in 0..packet.payload.len() {
            assert!(
                handle_npc_menu(
                    &mut state,
                    &Message::new(32, packet.payload[..length].to_vec())
                )
                .is_err()
            );
            assert_eq!(state.npc_dialog.as_ref().unwrap().avatar, Some(1410));
        }
        let mut partial_avatar = packet.payload.to_vec();
        partial_avatar.push(1);
        assert!(handle_npc_menu(&mut state, &Message::new(32, partial_avatar)).is_err());
        assert_eq!(state.npc_dialog.as_ref().unwrap().avatar, Some(1410));
    }
}

pub(crate) fn strip_task_id_suffix(name: &str) -> &str {
    let trimmed = name.trim();
    if let Some(open) = trimmed.rfind('[') {
        if trimmed.ends_with(']')
            && trimmed[open + 1..trimmed.len() - 1]
                .chars()
                .all(|c| c.is_ascii_digit())
        {
            return trimmed[..open].trim();
        }
    }
    trimmed
}

fn announce_current_task_via_guide_pet(state: &mut GameState, is_new_main_task: bool) {
    let Some(task) = state.task.as_ref() else {
        return;
    };
    let idx = usize::try_from(task.index).unwrap_or(0);
    let raw_content = task
        .sub_contents
        .get(idx)
        .map(|s| s.trim_start_matches('#').trim())
        .unwrap_or("");
    let sub_name = task.sub_names.get(idx).map(|s| s.trim()).unwrap_or("");
    let clean_title = strip_task_id_suffix(&task.name);

    let speech = if is_new_main_task {
        if !raw_content.is_empty() && raw_content != sub_name {
            format!("|1|Nhiệm vụ mới: {clean_title}\n|0|{raw_content}")
        } else if !sub_name.is_empty() {
            format!("|1|Nhiệm vụ mới: {clean_title}\n|2|{sub_name}")
        } else if !clean_title.is_empty() {
            format!("|1|Nhiệm vụ mới: {clean_title}")
        } else {
            return;
        }
    } else if !raw_content.is_empty() && raw_content != sub_name {
        format!("|1|Nhiệm vụ tiếp theo:\n|0|{raw_content}")
    } else if !sub_name.is_empty() {
        format!("|1|Nhiệm vụ tiếp theo:\n|2|{sub_name}")
    } else {
        return;
    };

    state.info_guide.enqueue_task(speech);
}

fn handle_next_sub_task(state: &mut GameState) {
    if let Some(task) = &mut state.task {
        let max_idx = task
            .sub_names
            .len()
            .saturating_sub(1)
            .min(usize::from(i8::MAX as u8)) as i8;
        task.index = task.index.saturating_add(1).min(max_idx);
        task.count = 0;
    }
    announce_current_task_via_guide_pet(state, false);
}

fn handle_main_task(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let task_id = r.read_i16()?;
    let index = r.read_i8()?;
    let name = r.read_utf()?;
    let detail = r.read_utf()?;
    let sub_len = usize::from(r.read_u8()?);
    let mut sub_names = Vec::with_capacity(sub_len);
    let mut sub_maps = Vec::with_capacity(sub_len);
    let mut sub_contents = Vec::with_capacity(sub_len);
    for _ in 0..sub_len {
        sub_names.push(r.read_utf()?);
        let _ = r.read_i8()?;
        sub_maps.push(r.read_i16()?);
        sub_contents.push(r.read_utf()?);
    }
    let mut count = 0;
    let mut sub_counts = vec![-1; sub_len];
    if r.remaining() >= 2 {
        count = r.read_i16()?;
        for slot in &mut sub_counts {
            if r.remaining() >= 2 {
                *slot = r.read_i16()?;
            }
        }
    }
    let prev_key = state.task.as_ref().map(|t| (t.task_id, t.index));
    state.task = Some(TaskInfo {
        task_id,
        index,
        name,
        detail,
        sub_names,
        sub_counts,
        sub_maps,
        sub_contents,
        count,
    });
    if let Some((prev_id, prev_idx)) = prev_key {
        if prev_id != task_id {
            announce_current_task_via_guide_pet(state, true);
        } else if prev_idx != index {
            announce_current_task_via_guide_pet(state, false);
        }
    }
    Ok(())
}

fn handle_bag_update(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_u8()?;
    if action == 0 {
        let inventory = read_item_container(&mut r)?;
        if crate::auto_items::ACTIVATION_SET_DISCARD_ENABLED
            && state.mod_config.auto_discard_non_skh
            && !state.mod_config.auto_discard_sets.is_empty()
        {
            track_activation_pickup_bag_update(state, &inventory);
        }
        state.player.inventory = inventory;
    } else if action == 2 {
        let slot = usize::from(r.read_u8()?);
        let qty = r.read_i64()?;
        state.mod_config.discard_picked_sets.remove(&slot);
        if let Some(Some(item)) = state.player.inventory.get_mut(slot) {
            if qty <= 0 {
                state.player.inventory[slot] = None;
            } else {
                item.quantity = qty;
            }
        }
    }
    Ok(())
}

fn track_activation_pickup_bag_update(state: &mut GameState, inventory: &[Option<ItemEntry>]) {
    use crate::auto_items::{is_selected_discard_set, item_discard_fingerprint};

    let previous = &state.player.inventory;
    let mut changed_slots = (0..previous.len().max(inventory.len())).filter(|&slot| {
        let identity = |item: &ItemEntry| (item_discard_fingerprint(item), item.quantity);
        previous.get(slot).and_then(Option::as_ref).map(identity)
            != inventory.get(slot).and_then(Option::as_ref).map(identity)
    });
    let Some(slot) = changed_slots.next() else {
        return;
    };
    if changed_slots.next().is_some() {
        // A sort or batch update can move indistinguishable copies between slots.
        state.mod_config.discard_picked_sets.clear();
        return;
    }
    state.mod_config.discard_picked_sets.remove(&slot);
    if previous.get(slot).is_none_or(Option::is_none)
        && let Some(item) = inventory.get(slot).and_then(Option::as_ref)
        && is_selected_discard_set(item, state)
    {
        state.mod_config.pending_discard_pickup = Some((slot, item_discard_fingerprint(item)));
    }
}

fn handle_body_update(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_u8()?;
    if action == 0 {
        let appearance_slots = |equipment: &[Option<ItemEntry>]| {
            [
                equipment.first().and_then(|s| s.as_ref()).map(|i| i.template_id),
                equipment.get(1).and_then(|s| s.as_ref()).map(|i| i.template_id),
                equipment.get(5).and_then(|s| s.as_ref()).map(|i| i.template_id),
            ]
        };
        let prev_slots = appearance_slots(&state.player.equipment);
        state.player.head = r.read_i16()?;
        state.player.equipment = read_item_container(&mut r)?;
        let next_slots = appearance_slots(&state.player.equipment);
        if !state.player.visuals.masked || prev_slots != next_slots {
            state
                .player
                .sync_parts_from_equipment(&state.item_templates);
        }
        state.shop_preview.head = None;
        state.shop_preview.body = None;
        state.shop_preview.leg = None;
    }
    Ok(())
}

fn handle_box_update(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_u8()?;
    if action == 0 {
        state.player.box_items = read_item_container(&mut r)?;
    } else if action == 1 {
        state.active_panel = ActivePanel::Box;
    } else if action == 2 {
        let index = usize::from(r.read_u8()?);
        let quantity = if r.remaining() >= 8 {
            r.read_i64()?
        } else {
            i64::from(r.read_i32()?)
        };
        if let Some(slot) = state.player.box_items.get_mut(index) {
            if quantity <= 0 {
                *slot = None;
            } else if let Some(item) = slot {
                item.quantity = quantity;
            }
        }
    }
    Ok(())
}

fn apply_synced_gold(state: &mut GameState, new_gold: i64) {
    if state.player.gold_synced {
        let delta = new_gold.saturating_sub(state.player.gold);
        if delta > 0 {
            state.farm_stats.gold_gained = state.farm_stats.gold_gained.saturating_add(delta);
        }
    } else {
        state.player.gold_synced = true;
    }
    state.player.gold = new_gold;
}

fn handle_currency_update(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let new_gold = r.read_i64()?;
    apply_synced_gold(state, new_gold);
    state.player.gems = r.read_i64()?;
    state.player.ruby = r.read_i64()?;
    Ok(())
}

fn handle_gold_delta(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let delta = r.read_i64()?;
    state.player.gold_synced = true;
    state.player.gold = state.player.gold.saturating_add(delta);
    if delta > 0 {
        state.farm_stats.gold_gained = state.farm_stats.gold_gained.saturating_add(delta);
        state.push_log(format!("+{} vàng", format_number_vi(delta)));
        let mut fly = crate::combat::FlyText::new(
            format!("+{}", format_number_vi(delta)),
            state.player.x,
            state.player.y.saturating_sub(46),
            crate::combat::FlyTextColor::Yellow,
        );
        fly.dy = -2;
        state.add_fly_text(fly);
    }
    Ok(())
}
fn handle_player_join(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let id = r.read_i32()?;
    let clan_id = r.read_i32()?;
    let _level = r.read_u8()?;
    let _invisible = r.read_bool()?;
    let pk_type = r.read_i8()?;
    let _class = r.read_i8()?;
    let gender = r.read_i8()?;
    let head = r.read_i16()?;
    let name = r.read_utf()?;
    let hp = r.read_i64()?;
    let max_hp = r.read_i64()?;
    let body = r.read_i16()?;
    let leg = r.read_i16()?;
    let bag = r.read_u8()?;
    let _ = r.read_i8()?;
    let x = r.read_i16()?;
    let y = r.read_i16()?;
    let _eff_hp = r.read_i16()?;
    let _eff_mp = r.read_i16()?;
    let eff_count = usize::from(r.read_u8()?);
    for _ in 0..eff_count {
        let _ = r.read_u8()?;
        let _ = r.read_i32()?;
        let _ = r.read_i32()?;
        let _ = r.read_i16()?;
    }
    let teleport = if r.remaining() > 0 {
        let raw = r.read_i8()?;
        if (1..=3).contains(&raw) { raw as u8 } else { 0 }
    } else {
        0
    };
    let monkey = if r.remaining() > 0 { r.read_i8()? } else { 0 };
    let mount = if r.remaining() >= 2 {
        r.read_i16()?
    } else {
        -1
    };
    let flag = if r.remaining() > 0 { r.read_i8()? } else { 0 };
    let is_fused = if r.remaining() > 0 { r.read_u8()? == 1 } else { false };
    let aura = if r.remaining() >= 2 {
        r.read_i16()?
    } else {
        -1
    };
    let set_effect = if r.remaining() > 0 { r.read_i8()? } else { -1 };
    let hat = if r.remaining() >= 2 {
        r.read_i16()?
    } else {
        -1
    };
    let mut visuals =
        crate::character_visuals::CharacterVisuals::appearance(aura, monkey, set_effect);
    visuals.is_fused = is_fused;
    visuals.hat = hat;
    visuals.mount.set_id(mount);

    state.remote_players.insert(
        id,
        RemotePlayer {
            id,
            clan_id,
            name,
            gender,
            head,
            body,
            leg,
            bag,
            x,
            y,
            dir: 1,
            hp,
            max_hp,
            pk_type,
            flag,
            visuals,
            dead: hp <= 0,
            chat: None,
            target_x: x,
            target_y: y,
            status_me: 1,
            cf: 0,
            cycle: 0,
            attack_state: None,
            speed: 4,
            ..Default::default()
        },
    );
    crate::transport::arrive(state, id, teleport);
    Ok(())
}

fn handle_player_exit(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let id = r.read_i32()?;
    state.remote_players.remove(&id);
    if state.target.player_id == Some(id) {
        state.target.player_id = None;
    }
    Ok(())
}

fn handle_player_move(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let id = r.read_i32()?;
    let x = r.read_i16()?;
    let y = r.read_i16()?;
    if let Some(p) = state.remote_players.get_mut(&id) {
        crate::remote_movement::enqueue(p, x, y, false);
    }
    Ok(())
}

fn handle_player_die_observer(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let id = if msg.payload.len() >= 9 {
        r.read_i32()?
    } else {
        i32::from(r.read_i16()?)
    };
    let _pk = r.read_u8()?;
    let x = r.read_i16()?;
    let y = r.read_i16()?;
    crate::combat_runtime::start_death(state, id, x, y);
    Ok(())
}

fn handle_self_die(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let _pk = r.read_i8()?;
    let x = r.read_i16()?;
    let y = r.read_i16()?;
    if r.remaining() >= 8 {
        state.player.power = r.read_i64()?;
    }
    crate::combat_runtime::start_death(state, state.player.id, x, y);
    state.push_log("Nhân vật đã kiệt sức! Nhấn R để hồi sinh hoặc H để về nhà.");
    Ok(())
}

fn handle_zone_chat(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let player_id = r.read_i32()?;
    let text = r.read_utf()?;
    let bubble = ChatBubble {
        text: text.clone(),
        expires_at: Instant::now() + Duration::from_secs(5),
    };
    if player_id == state.player.id {
        state.player.chat = Some(bubble);
        state.push_log(format!("[{}] {}", state.player.name, text));
    } else {
        if state.player.id > 0 && player_id == state.player.id.saturating_neg() {
            state.mod_config.pet_last_call = Some((text.clone(), Instant::now()));
        }
        if let Some(p) = state.remote_players.get_mut(&player_id) {
            let name = p.name.clone();
            p.chat = Some(bubble);
            state.push_log(format!("[{name}] {text}"));
        } else {
            state.push_log(format!("[#{player_id}] {text}"));
        }
    }
    Ok(())
}

/// Exact port of C# `Controller.cs:2750-2789` (`case 92` -> `GameScr.info2.addInfoWithChar`).
fn handle_global_chat(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let sender = r.read_utf()?;
    let raw_text = r.read_utf()?;
    let clean_text = strip_legacy_color_prefix(&raw_text).to_owned();
    if sender.is_empty() {
        state.push_log(clean_text.clone());
        state.push_info_toast(clean_text);
        return Ok(());
    }
    let mut player_id = 0_i32;
    let mut head = -1_i16;
    let mut head_icon = -1_i16;
    let mut is_private = false;
    if r.remaining() >= 4 {
        player_id = r.read_i32()?;
    }
    if r.remaining() >= 11 {
        head = r.read_i16()?;
        head_icon = r.read_i16()?;
        let _body = r.read_i16()?;
        let _bag = r.read_i16()?;
        let _leg = r.read_i16()?;
        let b45 = r.read_i8()?;
        is_private = b45 != 0;
    } else if r.remaining() >= 1 {
        let mut last = 0_i8;
        while r.remaining() > 0 {
            last = r.read_i8()?;
        }
        is_private = last != 0;
    }
    let duration_secs = (clean_text.chars().count().clamp(35, 100) as f32) * 0.1;
    let tag = if is_private { "Riêng" } else { "Thế giới" };
    state.push_log(format!("[{tag}] {sender}: {clean_text}"));
    let entry = GlobalChatMessage {
        sender,
        text: clean_text,
        player_id,
        head,
        head_icon,
        is_private,
        received_at: Instant::now(),
        duration_secs,
    };
    if state.global_chat_feed.len() >= 20 {
        state.global_chat_feed.pop_front();
    }
    state.global_chat_feed.push_back(entry.clone());
    if state.mod_config.show_world_chat {
        if state.world_chat_queue.len() >= 10 {
            state.world_chat_queue.pop_front();
        }
        if state.world_chat_queue.is_empty() {
            state.world_chat_active_started_at = Some(Instant::now());
        }
        state.world_chat_queue.push_back(entry);
    }
    Ok(())
}

fn strip_legacy_color_prefix(raw: &str) -> &str {
    if let Some(rest) = raw.strip_prefix('|') {
        if let Some(end) = rest.find('|') {
            if end <= 2 && rest[..end].chars().all(|c| c.is_ascii_digit() || c == '-') {
                return &rest[end + 1..];
            }
        }
    }
    raw
}

fn handle_player_attack_npc(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let actor_id = reader.read_i32()?;
    let skill_id = i16::from(reader.read_u8()?);
    let mut targets = Vec::new();
    while reader.remaining() > 0 {
        targets.push(reader.read_u8()?);
    }
    if actor_id != state.player.id {
        crate::combat_runtime::begin_attack(state, actor_id, skill_id, targets, Vec::new());
    }
    Ok(())
}

fn handle_player_attack_player(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let actor_id = reader.read_i32()?;
    let skill_id = i16::from(reader.read_u8()?);
    let count = reader.read_u8()?;
    let mut targets = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        targets.push(reader.read_i32()?);
    }
    let hit = if reader.remaining() > 0 && reader.read_u8()? == 1 {
        let skill_type = reader.read_u8()?;
        let damage = reader.read_i64()?;
        let fatal = reader.read_bool()?;
        let critical = reader.read_bool()?;
        Some((
            skill_type,
            crate::combat_runtime::PendingHit {
                damage,
                critical,
                fatal,
            },
        ))
    } else {
        None
    };
    if actor_id != state.player.id {
        if let Some(player) = state.remote_players.get_mut(&actor_id) {
            if let Some(point) = player.movement.current {
                player.movement.shadow = Some((player.x, player.y, 10));
                player.x = point.x;
                player.y = point.y;
            }
        }
        crate::combat_runtime::begin_attack(state, actor_id, skill_id, Vec::new(), targets.clone());
    }
    if let (Some(id), Some((skill_type, hit))) = (targets.last().copied(), hit) {
        if skill_type == 0 {
            crate::combat_runtime::apply_pending_hit(state, id, hit);
        } else if id == state.player.id {
            state.player.pending_hit = Some(hit);
        } else if let Some(player) = state.remote_players.get_mut(&id) {
            player.pending_hit = Some(hit);
        }
    }
    Ok(())
}

fn handle_npc_miss(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let index = reader.read_u8()?;
    let hp = if reader.remaining() >= 8 {
        Some(reader.read_i64()?)
    } else {
        None
    };
    if let Some(mob) = state.map.mob_mut(index) {
        if let Some(hp) = hp {
            mob.hp = hp;
        }
        let height = state
            .mob_visuals
            .get(&mob.template_id)
            .map_or(24, |data| data.height);
        let (x, y) = (mob.x, mob.y.saturating_sub(height));
        state.add_fly_text(crate::combat::FlyText::new(
            "Hụt".to_owned(),
            x,
            y,
            crate::combat::FlyTextColor::Miss,
        ));
    }
    Ok(())
}

fn handle_mob_damaged(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let index = reader.read_u8()?;
    let hp_remaining = reader.read_i64()?;
    let damage = reader.read_i64()?;
    let critical = if reader.remaining() > 0 {
        reader.read_bool()?
    } else {
        false
    };
    let effect_id = if reader.remaining() >= 4 {
        reader.read_i32()?
    } else {
        -1
    };
    let Some(template_id) = state.map.mob(index).map(|m| m.template_id) else {
        return Ok(());
    };
    let mobile = state
        .mob_templates
        .get(usize::from(template_id))
        .filter(|t| t.id == template_id)
        .or_else(|| state.mob_templates.iter().find(|t| t.id == template_id))
        .is_none_or(|template| template.mob_type != 0);
    let height = state
        .mob_visuals
        .get(&template_id)
        .map_or(24, |data| data.height);
    let Some(mob) = state.map.mob_mut(index) else {
        return Ok(());
    };
    mob.hp = hp_remaining.max(0);
    if damage == 1 {
        return Ok(());
    }
    if damage > 1 {
        mob.set_injure(0, if mobile { 30 } else { 0 });
    }
    mob.last_damage = Some((damage, critical, Instant::now()));
    if damage == 0 {
        mob.x = mob.x_first;
        mob.y = mob.y_first;
    } else if damage > 0 {
        mob.hit_flash_ticks = 4;
    }
    let (x, y) = (mob.x, mob.y);
    let (text, color, lift) = if critical {
        (
            format!("-{}", format_number_vi(damage)),
            crate::combat::FlyTextColor::Fatal,
            10_i16,
        )
    } else if damage == 0 {
        ("Hụt".to_owned(), crate::combat::FlyTextColor::Miss, 0_i16)
    } else if damage < 0 {
        (
            format!("+{}", format_number_vi(damage.saturating_neg())),
            crate::combat::FlyTextColor::Green,
            0_i16,
        )
    } else {
        (
            format!("-{}", format_number_vi(damage)),
            crate::combat::FlyTextColor::Orange,
            0_i16,
        )
    };
    state.add_fly_text(crate::combat::FlyText::new(
        text,
        x,
        y.saturating_sub(height).saturating_sub(lift),
        color,
    ));
    if damage > 0 {
        state.spawn_attack_impact(x, y.saturating_sub(height / 2), critical);
        if critical {
            state.sound.explode_1();
        } else {
            state.sound.char_punch(false, 0.25, state.combat_seed);
        }
    }
    if let Ok(id) = i16::try_from(effect_id) {
        if id >= 0 && state.world_effects.len() < 256 {
            state
                .world_effects
                .push(crate::world_effects::WorldEffect::new(id, x, y, 1));
        }
    }
    Ok(())
}

fn handle_mob_died(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let mob_idx = r.read_u8()?;
    let damage = r.read_i64()?;
    let critical = r.read_bool()?;
    let drop_count = usize::from(r.read_u8()?);

    let mut died_soul_origin: Option<(f32, f32)> = None;
    let last_attacker = state.mob_last_attackers.remove(&mob_idx);
    if let Some(mob) = state.map.mob_mut(mob_idx) {
        let was_dying = matches!(mob.status, 0 | 1) && mob.hp == 0;
        if !was_dying {
            mob.start_die(state.player.dir);
            mob.hit_flash_ticks = 5;
        }
        mob.last_damage = Some((damage, critical, Instant::now()));
        let height = state
            .mob_visuals
            .get(&mob.template_id)
            .map_or(24, |data| data.height);
        let lift = if critical { 10_i16 } else { 0_i16 };
        let (x, y) = (mob.x, mob.y.saturating_sub(height).saturating_sub(lift));
        if !was_dying {
            if !matches!(mob.template_id, 0 | 76 | 103) {
                died_soul_origin = Some((
                    f32::from(mob.x),
                    f32::from(mob.y.saturating_sub(height / 2)),
                ));
            }
            state.farm_stats.mobs_killed = state.farm_stats.mobs_killed.saturating_add(1);
            let (text, color) = if critical {
                (
                    format!("-{}", format_number_vi(damage)),
                    crate::combat::FlyTextColor::Fatal,
                )
            } else {
                (
                    format!("-{}", format_number_vi(damage)),
                    crate::combat::FlyTextColor::Orange,
                )
            };
            state.add_fly_text(crate::combat::FlyText::new(text, x, y, color));
            if damage > 0 {
                state.spawn_attack_impact(x, y.saturating_add(height / 2), critical);
                state.sound.explode_1();
            }
        }
    }
    let mut drop_combo_owner: Option<i32> = None;
    for _ in 0..drop_count {
        let item_map_id = r.read_i16()?;
        let template_id = r.read_i16()?;
        let x = r.read_i16()?;
        let y = r.read_i16()?;
        let owner_id = r.read_i32()?;
        if drop_combo_owner.is_none()
            && owner_id != -1
            && state.actor_has_van_hon_phien_combo(owner_id)
        {
            drop_combo_owner = Some(owner_id);
        }
        upsert_map_item(
            state,
            MapItemEntity {
                item_map_id,
                template_id,
                x,
                y,
                owner_id,
                pick_attempts: 0,
            },
        );
    }
    if let Some((mx, my)) = died_soul_origin {
        let killer_id = last_attacker
            .filter(|&id| state.actor_has_van_hon_phien_combo(id))
            .or(drop_combo_owner)
            .or_else(|| {
                let attacked_by_someone_else =
                    last_attacker.is_some_and(|id| id != state.player.id);
                if !attacked_by_someone_else && state.local_has_van_hon_phien_combo() {
                    let dist = (f32::from(state.player.x) - mx)
                        .hypot(f32::from(state.player.y) - my);
                    (dist <= 480.0).then_some(state.player.id)
                } else {
                    None
                }
            });
        if let Some(killer_id) = killer_id {
            state.spawn_van_hon_phien_soul_flight(mx, my, killer_id);
        }
    }
    Ok(())
}

fn handle_mob_respawn(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let mob_idx = r.read_u8()?;
    let sys = r.read_i8()?;
    let level_boss = r.read_i8()?;
    let hp = r.read_i64()?;
    state.mob_last_attackers.remove(&mob_idx);
    if let Some(mob) = state.map.mob_mut(mob_idx) {
        mob.x = mob.x_first;
        mob.y = mob.y_first;
        mob.sys = u8::try_from(sys).unwrap_or(0);
        mob.level_boss = u8::try_from(level_boss).unwrap_or(0);
        // Exact port of `Pk9rPickMob.UpdateCountDieMob` (`Pk9rPickMob.cs:410-416`).
        if mob.level_boss != 0 {
            mob.count_die = 0;
        }
        mob.hp = hp;
        mob.max_hp = hp;
        mob.status = 5;
        mob.injure_then_die = false;
        mob.p1 = 0;
        mob.p2 = 0;
        mob.p3 = 0;
        mob.tick = 0;
        mob.frame = 0;
        mob.is_busy_attack = false;
        mob.target_char_id = None;
        mob.attack_dame = 0;
        mob.attack_dame_mp = 0;
        mob.last_damage = None;
        mob.conditions = Default::default();
        mob.status_effects = Default::default();
        mob.time_status = 0;
        mob.force_wait = 0;
        state
            .server_effects
            .push(crate::combat::ActiveServerEffect::new_at_pos(
                60, mob.x, mob.y, 1, 0,
            ));
    }
    Ok(())
}

fn queue_mob_attack(state: &mut GameState, index: u8, target_id: i32, damage: i64, damage_mp: i64) {
    let Some(target) = crate::combat_runtime::target(state, None, Some(target_id)) else {
        return;
    };
    if let Some(mob) = state.map.mob_mut(index) {
        if mob.is_busy_attack {
            crate::combat_runtime::injure_character(state, target_id, damage, damage_mp, false);
        } else {
            let visual = state.mob_visuals.get(&mob.template_id);
            let width = visual.map_or(24, |data| data.width);
            let height = visual.map_or(24, |data| data.height);
            mob.set_attack(
                target_id, target.x, target.y, width, height, damage, damage_mp,
            );
        }
    } else {
        crate::combat_runtime::injure_character(state, target_id, damage, damage_mp, false);
    }
}

fn handle_mob_condition(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let index = reader.read_u8()?;
    if msg.command == 87 {
        let max_hp = reader.read_i64()?;
        if let Some(mob) = state.map.mob_mut(index) {
            mob.max_hp = max_hp;
        }
    } else {
        let enabled = reader.read_bool()?;
        if let Some(mob) = state.map.mob_mut(index) {
            match msg.command {
                81 => mob.conditions.disabled = enabled,
                82 => mob.conditions.immobile = enabled,
                85 => mob.conditions.fire = enabled,
                86 => {
                    mob.conditions.ice = enabled;
                    if !enabled {
                        state
                            .server_effects
                            .push(crate::combat::ActiveServerEffect::new_at_pos(
                                77,
                                mob.x,
                                mob.y.saturating_sub(9),
                                1,
                                0,
                            ));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn handle_character_damage(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let id = reader.read_i32()?;
    let hp = reader.read_i64()?;
    let damage = reader.read_i64()?;
    let critical = if reader.remaining() > 0 {
        reader.read_bool()?
    } else {
        false
    };
    let effect = if reader.remaining() >= 4 {
        i16::try_from(reader.read_i32()?).unwrap_or(-1)
    } else if reader.remaining() >= 1 {
        i16::from(reader.read_i8()?)
    } else {
        -1
    };
    let (x, y, pk) = if id == state.player.id {
        state.player.hp = hp.max(0);
        if damage != 0 {
            state.player.is_injure = 6;
        }
        (state.player.x, state.player.y, state.player.pk_type)
    } else if let Some(player) = state.remote_players.get_mut(&id) {
        player.hp = hp.max(0);
        if damage != 0 {
            player.is_injure = 6;
        }
        (player.x, player.y, player.pk_type)
    } else {
        return Ok(());
    };
    if damage != 0 {
        state
            .server_effects
            .push(crate::combat::ActiveServerEffect::new_on_char(
                8, id, x, y, 1,
            ));
    }
    if effect >= 0 && state.world_effects.len() < 256 {
        state
            .world_effects
            .push(crate::world_effects::WorldEffect::new(effect, x, y, 1));
    }
    if pk != 4 {
        let (text, color, lift) = if damage == 0 {
            ("Hụt".to_owned(), crate::combat::FlyTextColor::Miss, 0_i16)
        } else if critical {
            (
                format!("-{}", format_number_vi(damage)),
                crate::combat::FlyTextColor::Fatal,
                10_i16,
            )
        } else {
            (
                format!("-{}", format_number_vi(damage)),
                if id == state.player.id {
                    crate::combat::FlyTextColor::Red
                } else {
                    crate::combat::FlyTextColor::Orange
                },
                0_i16,
            )
        };
        state.add_fly_text(crate::combat::FlyText::new(
            text,
            x,
            y.saturating_sub(32).saturating_sub(lift),
            color,
        ));
    }
    Ok(())
}

fn handle_self_damaged_by_mob(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let index = reader.read_u8()?;
    let damage = reader.read_i64()?;
    let damage_mp = if reader.remaining() >= 8 {
        reader.read_i64()?
    } else {
        0
    };
    queue_mob_attack(state, index, state.player.id, damage, damage_mp);
    Ok(())
}

fn handle_player_damaged_by_mob(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let index = reader.read_u8()?;
    let target_id = reader.read_i32()?;
    let hp_remaining = reader.read_i64()?;
    let hp = if target_id == state.player.id {
        Some(state.player.hp)
    } else {
        state.remote_players.get(&target_id).map(|player| player.hp)
    };
    if let Some(hp) = hp {
        queue_mob_attack(state, index, target_id, hp.saturating_sub(hp_remaining), 0);
    }
    Ok(())
}

fn handle_map_item_drop(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let item_map_id = r.read_i16()?;
    let template_id = r.read_i16()?;
    let x = r.read_i16()?;
    let y = r.read_i16()?;
    let owner_id = r.read_i32()?;
    upsert_map_item(
        state,
        MapItemEntity {
            item_map_id,
            template_id,
            x,
            y,
            owner_id,
            pick_attempts: 0,
        },
    );
    Ok(())
}

fn upsert_map_item(state: &mut GameState, item: MapItemEntity) {
    if let Some(existing) = state
        .map
        .items
        .iter_mut()
        .find(|i| i.item_map_id == item.item_map_id)
    {
        *existing = item;
    } else {
        state.map.items.push(item);
    }
}

fn handle_map_item_picked(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let bag_addition = state.mod_config.pending_discard_pickup.take();
    let mut r = msg.reader();
    let item_map_id = r.read_i16()?;
    let picked = state
        .map
        .items
        .iter()
        .find(|i| i.item_map_id == item_map_id)
        .cloned();
    state.map.items.retain(|i| i.item_map_id != item_map_id);
    if state.target.item_map_id == Some(item_map_id) {
        state.target.item_map_id = None;
    }
    let detail = if r.remaining() > 0 {
        r.read_utf()?
    } else {
        String::new()
    };
    let quantity = if r.remaining() >= 2 {
        i64::from(r.read_i16()?)
    } else {
        0
    };
    let (template_id, item_type, name, icon_id) = if let Some(item) = &picked {
        let (name, icon_id, item_type) = state.item_templates.get(&item.template_id).map_or_else(
            || (format!("Vật phẩm #{}", item.template_id), 0, None),
            |tpl| (tpl.name.clone(), tpl.icon_id, Some(tpl.item_type)),
        );
        (item.template_id, item_type, name, icon_id)
    } else {
        (-1, None, String::new(), 0)
    };
    if let Some((slot, fingerprint)) = bag_addition
        && fingerprint.0 == template_id
        && state
            .player
            .inventory
            .get(slot)
            .and_then(Option::as_ref)
            .is_some_and(|item| item.quantity == quantity)
    {
        state.mod_config.discard_picked_sets.insert(slot, fingerprint);
    }
    if !detail.is_empty() {
        state.push_log(detail.clone());
    }
    // Exact C# Controller.cs:3310-3324: currency pickups float as Yellow/Green/Red FlyText
    // instead of popping the InfoMe bird.
    if matches!(item_type, Some(9 | 10 | 34)) && quantity > 0 {
        let color = match item_type {
            Some(9) => crate::combat::FlyTextColor::Yellow,
            Some(10) => crate::combat::FlyTextColor::Green,
            _ => crate::combat::FlyTextColor::Red,
        };
        let mut fly = crate::combat::FlyText::new(
            format!("+{}", format_number_vi(quantity)),
            state.player.x,
            state.player.y.saturating_sub(46),
            color,
        );
        fly.dy = -2;
        state.add_fly_text(fly);
    } else if should_notify_item_pickup(template_id, item_type, &name, &detail) {
        if !detail.is_empty() {
            state.push_info_toast(detail.clone());
        } else if !name.is_empty() {
            let notice = if quantity > 1 {
                format!("Bạn nhận được {} {name}", format_number_vi(quantity))
            } else {
                format!("Bạn nhận được {name}")
            };
            state.push_info_toast(notice);
        }
    }
    if picked.is_some() {
        if state.loot_history.len() >= 60 {
            state.loot_history.pop_front();
        }
        state
            .loot_history
            .push_back(crate::state::LootHistoryEntry {
                template_id,
                name,
                icon_id,
                detail,
            });
    }
    Ok(())
}

fn handle_map_item_removed(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let item_map_id = r.read_i16()?;
    state.map.items.retain(|i| i.item_map_id != item_map_id);
    if state.target.item_map_id == Some(item_map_id) {
        state.target.item_map_id = None;
    }
    Ok(())
}

fn handle_zone_list(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let count = usize::from(r.read_u8()?);
    let mut zones = Vec::with_capacity(count);
    for _ in 0..count {
        let zone_id = r.read_u8()?;
        let status = r.read_u8()?;
        let current_players = r.read_i8()?;
        let max_players = r.read_i8()?;
        let ranks = if r.read_u8()? == 1 {
            Some([
                (r.read_utf()?, r.read_i32()?),
                (r.read_utf()?, r.read_i32()?),
            ])
        } else {
            None
        };
        zones.push(ZoneEntry {
            zone_id,
            status,
            current_players,
            max_players,
            ranks,
        });
    }
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing zone data"));
    }
    state.zones = zones;
    let requested_in_menu = state.zone_list_request.take().is_some();
    if state.mod_config.silent_zone_query {
        state.mod_config.silent_zone_query = false;
    } else if !requested_in_menu || state.active_panel == ActivePanel::ZoneList {
        state.active_panel = ActivePanel::ZoneList;
    }
    Ok(())
}

fn handle_shop_open(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let shop_type = r.read_u8()?;
    if !matches!(shop_type, 0..=4 | 8) {
        return Err(ProtocolError::InvalidFrame("unknown shop type"));
    }
    let tab_count = usize::from(r.read_u8()?);
    let mut tabs = Vec::with_capacity(tab_count);
    for _ in 0..tab_count {
        let name = r.read_utf()?;
        let page_count = if shop_type == 2 { r.read_u8()? } else { 0 };
        let item_count = usize::from(r.read_u8()?);
        let mut offers = Vec::with_capacity(item_count);
        for _ in 0..item_count {
            let template_id = r.read_i16()?;
            let mut offer = ShopOffer {
                template_id,
                quantity: 1,
                head: -1,
                body: -1,
                leg: -1,
                bag: -1,
                ..Default::default()
            };
            if template_id == -1 {
                offers.push(offer);
                continue;
            }
            match shop_type {
                0 | 8 => {
                    offer.gold_cost = r.read_i64()?;
                    offer.gem_cost = r.read_i64()?;
                    if shop_type == 8 {
                        offer.quantity = r.read_i64()?;
                    }
                }
                1 => offer.potential_cost = r.read_i64()?,
                2 => {
                    offer.listing_id = r.read_i16()?;
                    offer.gold_cost = r.read_i64()?;
                    offer.gem_cost = r.read_i64()?;
                    offer.buy_type = r.read_i8()?;
                    offer.quantity = i64::from(r.read_i32()?);
                    offer.is_own = r.read_i8()? != 0;
                }
                3 => {
                    offer.icon_id = r.read_i16()?;
                    offer.special_cost = r.read_i64()?;
                }
                4 => offer.reason = r.read_utf()?,
                _ => unreachable!(),
            }
            let opt_count = usize::from(r.read_u8()?);
            let mut options = Vec::with_capacity(opt_count);
            for _ in 0..opt_count {
                options.push(ItemOptionValue {
                    option_id: read_option_id(&mut r)?,
                    param: r.read_u16()?,
                });
            }
            let is_new = r.read_u8()? != 0;
            let has_appearance = r.read_u8()? != 0;
            if has_appearance {
                offer.head = r.read_i16()?;
                offer.body = r.read_i16()?;
                offer.leg = r.read_i16()?;
                offer.bag = r.read_i16()?;
            }
            offer.options = options;
            offer.is_new = is_new;
            offers.push(offer);
        }
        tabs.push(ShopTab {
            name,
            page_count,
            offers,
        });
    }
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing shop data"));
    }
    state.shop = Some(ShopState {
        shop_type,
        tabs,
        active_tab: 0,
        selected_offer: None,
    });
    state.clear_shop_preview();
    state.item_dialog_open = false;
    state.active_panel = ActivePanel::Shop;
    Ok(())
}

fn handle_detailed_stats(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let version = r.read_u8()?;
    let subject = usize::from(r.read_u8()?);
    let available = r.read_u8()? != 0;
    let count = usize::from(r.read_u8()?);
    if version != 1 || subject > 1 || count > 64 || available == (count == 0) {
        return Err(ProtocolError::InvalidFrame("invalid detailed stat header"));
    }
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        let label = r.read_utf()?;
        let value = r.read_utf()?;
        if label.encode_utf16().count() > 64 || value.encode_utf16().count() > 96 {
            return Err(ProtocolError::InvalidFrame("detailed stat row too long"));
        }
        rows.push((label, value));
    }
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing detailed stat data"));
    }
    state.detailed_stats[subject] = Some(DetailedStatsSnapshot {
        available,
        rows,
        received_at: Instant::now(),
    });
    Ok(())
}

/// Port of `Controller.cs:1689-1788` (`case -107`).
/// Parses atomically so malformed or truncated payloads never corrupt existing pet state.
fn handle_pet_info(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let mode = r.read_i8()?;
    match mode {
        0 => {
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame("trailing pet mode 0 bytes"));
            }
            state.player.have_pet = false;
            state.pet = PetState::default();
            Ok(())
        }
        1 => {
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame("trailing pet mode 1 bytes"));
            }
            state.player.have_pet = true;
            Ok(())
        }
        2 => {
            let avatar = r.read_i16()?;
            let equipment = read_item_container(&mut r)?;
            let hp = r.read_i64()?;
            let max_hp = r.read_i64()?;
            let mp = r.read_i64()?;
            let max_mp = r.read_i64()?;
            let damage = r.read_i64()?;
            let name = r.read_utf()?;
            let level_text = r.read_utf()?;
            let power = r.read_i64()?;
            let potential = r.read_i64()?;
            let status = r.read_i8()?;
            let stamina = r.read_i16()?;
            let max_stamina = r.read_i16()?;
            let critical = r.read_i8()?;
            let defense = r.read_i64()?;
            let skill_count = r.read_i8()?;
            if !(0..=16).contains(&skill_count) {
                return Err(ProtocolError::InvalidFrame("invalid pet skill count"));
            }
            let mut skills = Vec::with_capacity(skill_count as usize);
            for _ in 0..skill_count {
                let skill_id = r.read_i16()?;
                if skill_id == -1 {
                    let unlock_text = r.read_utf()?;
                    skills.push(PetSkillSlot::Locked { unlock_text });
                } else {
                    skills.push(PetSkillSlot::Learned { skill_id });
                }
            }
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame("trailing pet detail bytes"));
            }
            let appearance_slots = |equipment: &[Option<ItemEntry>]| {
                [0, 1, 5].map(|slot| {
                    equipment
                        .get(slot)
                        .and_then(Option::as_ref)
                        .map(|item| item.template_id)
                })
            };
            let appearance = state.pet.appearance.filter(|_| {
                avatar == state.pet.avatar
                    && (power < 1_500_000) == (state.pet.power < 1_500_000)
                    && appearance_slots(&equipment) == appearance_slots(&state.pet.equipment)
            });
            let mut next = PetState {
                loaded: true,
                avatar,
                appearance,
                head: avatar,
                body: 57,
                leg: 58,
                equipment,
                base_hp: state.pet.base_hp,
                base_mp: state.pet.base_mp,
                base_damage: state.pet.base_damage,
                base_defense: state.pet.base_defense,
                base_critical: state.pet.base_critical,
                hp,
                max_hp,
                mp,
                max_mp,
                damage,
                defense,
                critical,
                name,
                level_text,
                power,
                potential,
                status,
                stamina,
                max_stamina,
                skills,
            };
            next.sync_parts_from_equipment(&state.item_templates);
            state.player.have_pet = true;
            state.pet = next;
            Ok(())
        }
        _ => Err(ProtocolError::InvalidFrame("unknown pet info mode")),
    }
}

/// Port of `Controller.cs:1842-1850` (`case -109`).
fn handle_pet_base_stats(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let base_hp = r.read_i64()?;
    let base_mp = r.read_i64()?;
    let base_damage = r.read_i64()?;
    let base_defense = r.read_i64()?;
    let base_critical = r.read_i32()?;
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing pet base stat bytes"));
    }
    state.pet.base_hp = base_hp;
    state.pet.base_mp = base_mp;
    state.pet.base_damage = base_damage;
    state.pet.base_defense = base_defense;
    state.pet.base_critical = base_critical;
    Ok(())
}

/// Port of `Controller.cs:3537-3544` (`case 7`: server sell confirmation dialog).
fn handle_item_confirmation(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    use crate::state::{ItemConfirmation, ItemConfirmationKind};

    let mut r = msg.reader();
    let kind = match r.read_i8()? {
        0 => ItemConfirmationKind::Use,
        1 => ItemConfirmationKind::Drop,
        _ => return Err(ProtocolError::InvalidFrame("unknown item confirmation action")),
    };
    let container = r.read_i8()?;
    let slot = r.read_i8()?;
    let info = r.read_utf()?;
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing item confirmation bytes"));
    }
    let items = match container {
        0 => &state.player.equipment,
        1 => &state.player.inventory,
        2 => &state.player.box_items,
        _ => return Err(ProtocolError::InvalidFrame("unknown item confirmation container")),
    };
    if let Some(item) = usize::try_from(slot)
        .ok()
        .and_then(|index| items.get(index))
        .and_then(Option::as_ref)
    {
        state.pending_item_confirmation = Some(ItemConfirmation {
            kind,
            container,
            slot,
            template_id: item.template_id,
            info,
        });
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn item_confirmation_preserves_server_prompt_container_and_phase() {
    use crate::state::ItemConfirmationKind;

    let mut state = GameState::new("offline".to_owned(), 14445);
    state.player.inventory = vec![Some(ItemEntry {
        template_id: 495,
        quantity: 1,
        ..Default::default()
    })];
    state.player.equipment = vec![Some(ItemEntry {
        template_id: 2,
        quantity: 1,
        ..Default::default()
    })];
    for (action, container, kind, template, confirm) in [
        (0, 1, ItemConfirmationKind::Use, 495, 3),
        (1, 0, ItemConfirmationKind::Drop, 2, 2),
    ] {
        let prompt = "Bạn có chắc muốn tiếp tục?";
        let packet =
            nro_services::encode_item_action_confirmation(action, container, 0, prompt).unwrap();
        handle_item_confirmation(&mut state, &packet).unwrap();
        let pending = state.pending_item_confirmation.take().unwrap();
        assert_eq!(pending.info, prompt);
        assert_eq!(pending.kind, kind);
        assert_eq!(pending.template_id, template);
        assert_eq!(pending.kind.confirm_action(), confirm);
        assert_eq!(pending.container, container);
        assert_eq!(pending.slot, 0);
    }
}

fn handle_sale_request(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let item_type = r.read_i8()?;
    let slot = r.read_i16()?;
    let info = r.read_utf()?;
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing sale request bytes"));
    }
    state.pending_sale = Some(SaleConfirmation {
        item_type,
        slot,
        info,
    });
    Ok(())
}

fn read_clan_member(
    r: &mut MessageReader<'_>,
    has_cur_clan_point: bool,
) -> Result<ClanMember, ProtocolError> {
    let id = r.read_i32()?;
    let head = r.read_i16()?;
    let head_icon = r.read_i16()?;
    let leg = r.read_i16()?;
    let body = r.read_i16()?;
    let name = r.read_utf()?;
    let role = r.read_i8()?;
    let power_text = r.read_utf()?;
    let donate = r.read_i32()?;
    let receive_donate = r.read_i32()?;
    let clan_point = r.read_i32()?;
    let cur_clan_point = if has_cur_clan_point { r.read_i32()? } else { 0 };
    let join_time_sec = r.read_i32()?;
    Ok(ClanMember {
        id,
        head,
        head_icon,
        leg,
        body,
        name,
        role,
        power_text,
        donate,
        receive_donate,
        clan_point,
        cur_clan_point,
        join_time_sec,
    })
}

fn read_clan_message_entry(r: &mut MessageReader<'_>) -> Result<ClanMessageEntry, ProtocolError> {
    let msg_type = r.read_i8()?;
    let id = r.read_i32()?;
    let player_id = r.read_i32()?;
    let player_name = r.read_utf()?;
    let role = r.read_i8()?;
    let time = r.read_i32()?.wrapping_add(1_000_000_000);
    let mut entry = ClanMessageEntry {
        msg_type,
        id,
        player_id,
        player_name,
        role,
        time,
        ..Default::default()
    };
    if msg_type == 0 {
        entry.text = r.read_utf()?;
        entry.color = r.read_i8()?;
        entry.new_message = true;
    } else if msg_type == 1 {
        entry.receive = r.read_i8()?;
        entry.max_cap = r.read_i8()?;
        entry.new_message = r.read_i8()? == 1;
    } else if msg_type == 2 {
        entry.new_message = true;
    }
    Ok(entry)
}

/// Port of `Controller.cs:1376-1452` (`case -53`).
fn handle_my_clan(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let clan_id = r.read_i32()?;
    if clan_id == -1 {
        state.player.clan_id = -1;
        state.clan.my_clan = None;
        state.clan.viewed_members.clear();
        return Ok(());
    }
    let name = r.read_utf()?;
    let slogan = r.read_utf()?;
    let img_id = r.read_u8()?;
    let power_text = r.read_utf()?;
    let leader_name = r.read_utf()?;
    let curr_member = r.read_u8()?;
    let max_member = r.read_u8()?;
    let my_role = r.read_i8()?;
    let clan_point = r.read_i32()?;
    let level = r.read_i8()?;
    let mut members = Vec::with_capacity(usize::from(curr_member));
    for _ in 0..curr_member {
        members.push(read_clan_member(&mut r, true)?);
    }
    let msg_count = r.read_u8()?;
    let mut messages = Vec::with_capacity(usize::from(msg_count));
    for _ in 0..msg_count {
        messages.push(read_clan_message_entry(&mut r)?);
    }
    let next_level_exp = if r.remaining() >= 4 {
        r.read_i32()?
    } else {
        -1
    };
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing my_clan bytes"));
    }
    state.player.clan_id = clan_id;
    state.clan.my_clan = Some(ClanInfo {
        id: clan_id,
        name,
        slogan,
        img_id,
        power_text,
        leader_name,
        curr_member,
        max_member,
        my_role,
        clan_point,
        level,
        next_level_exp,
        members,
        messages,
    });
    Ok(())
}

/// Port of `Controller.cs:1453-1517` (`case -52`).
fn handle_clan_member_update(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_i8()?;
    match action {
        0 => {
            let member = read_clan_member(&mut r, false)?;
            if let Some(clan) = state.clan.my_clan.as_mut() {
                clan.members.push(member);
                clan.curr_member = clan.members.len().min(usize::from(u8::MAX)) as u8;
            }
        }
        1 => {
            let index = r.read_i8()?;
            if let Some(clan) = state.clan.my_clan.as_mut() {
                if let Ok(idx) = usize::try_from(index) {
                    if idx < clan.members.len() {
                        clan.members.remove(idx);
                        clan.curr_member = clan.members.len().min(usize::from(u8::MAX)) as u8;
                    }
                }
            }
        }
        2 => {
            let member = read_clan_member(&mut r, false)?;
            if let Some(clan) = state.clan.my_clan.as_mut() {
                if member.id == state.player.id {
                    clan.my_role = member.role;
                }
                if let Some(slot) = clan.members.iter_mut().find(|m| m.id == member.id) {
                    *slot = member;
                }
            }
        }
        _ => return Err(ProtocolError::InvalidFrame("unknown clan member action")),
    }
    Ok(())
}

/// Port of `Controller.cs:1368-1375` (`case -51`).
fn handle_clan_message(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let entry = read_clan_message_entry(&mut r)?;
    if let Some(clan) = state.clan.my_clan.as_mut() {
        if let Some(existing) = clan.messages.iter_mut().find(|m| m.id == entry.id) {
            *existing = entry;
        } else {
            clan.messages.insert(0, entry);
            if clan.messages.len() > 50 {
                clan.messages.truncate(50);
            }
        }
    }
    Ok(())
}

/// Port of `Controller.cs:1518-1546` (`case -50`).
fn handle_clan_member_list(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let count = r.read_i8()?;
    if count < 0 {
        return Err(ProtocolError::InvalidFrame("negative clan member count"));
    }
    let mut members = Vec::with_capacity(count as usize);
    for _ in 0..count {
        members.push(read_clan_member(&mut r, false)?);
    }
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing clan member list"));
    }
    state.clan.viewed_members = members;
    Ok(())
}

/// Port of `Controller.cs:1547-1583` (`case -47`).
fn handle_clan_search_list(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let count = r.read_i8()?;
    if count < 0 {
        return Err(ProtocolError::InvalidFrame("negative clan search count"));
    }
    if count == 0 {
        if r.remaining() != 0 {
            return Err(ProtocolError::InvalidFrame("trailing empty clan list"));
        }
        state.clan.search_results.clear();
        state.clan.search_report = Some("Không tìm thấy bang hội.".to_owned());
        return Ok(());
    }
    let mut clans = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let id = r.read_i32()?;
        let name = r.read_utf()?;
        let slogan = r.read_utf()?;
        let img_id = r.read_u8()?;
        let power_text = r.read_utf()?;
        let leader_name = r.read_utf()?;
        let curr_member = r.read_u8()?;
        let max_member = r.read_u8()?;
        let date = r.read_i32()?;
        clans.push(ClanSummary {
            id,
            name,
            slogan,
            img_id,
            power_text,
            leader_name,
            curr_member,
            max_member,
            date,
        });
    }
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing clan search list"));
    }
    state.clan.search_report = None;
    state.clan.search_results = clans;
    Ok(())
}

/// Port of `Controller.cs:1360-1367` (`case -57`).
fn handle_clan_invite(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let text = r.read_utf()?;
    let clan_id = r.read_i32()?;
    let code = r.read_i32()?;
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing clan invite bytes"));
    }
    state.clan.pending_invite = Some(ClanInvite {
        text,
        clan_id,
        code,
    });
    Ok(())
}

/// Port of `Controller.cs:1584-1620` (`case -46`).
fn handle_clan_flag_update(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_i8()?;
    if action == 1 || action == 3 {
        let count = usize::from(r.read_u8()?);
        let mut flags = Vec::with_capacity(count);
        for _ in 0..count {
            let id = r.read_u8()?;
            let name = r.read_utf()?;
            let gold = r.read_i32()?;
            let gems = r.read_i32()?;
            flags.push(ClanFlagOption {
                id,
                name,
                gold,
                gems,
            });
        }
        if r.remaining() != 0 {
            return Err(ProtocolError::InvalidFrame("trailing clan flag list bytes"));
        }
        state.clan.flag_options = flags;
    } else if action == 4 {
        let img_id = r.read_u8()?;
        let slogan = r.read_utf()?;
        if let Some(clan) = state.clan.my_clan.as_mut() {
            clan.img_id = img_id;
            clan.slogan = slogan;
        }
    }
    Ok(())
}

/// Port of `Controller.cs:1251-1273` (`case -62`: ClanImage icon IDs).
fn handle_clan_image(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let img_id = r.read_u8()?;
    let count = r.read_i8()?;
    if count <= 0 {
        return Ok(());
    }
    let mut icons = Vec::with_capacity(count as usize);
    for _ in 0..count {
        icons.push(r.read_i16()?);
    }
    state.clan.clan_images.insert(img_id, icons);
    Ok(())
}

/// Port of `Controller.cs:533-547` (`case -91`).
fn handle_capsule_map_list(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let count = r.read_i8()?;
    if count < 0 {
        return Err(ProtocolError::InvalidFrame("negative capsule map count"));
    }
    let mut maps = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let map_name = r.read_utf()?;
        let planet_name = r.read_utf()?;
        maps.push(CapsuleDestination {
            map_name,
            planet_name,
        });
    }
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing capsule map bytes"));
    }
    state.capsule_maps = maps;
    state.active_panel = ActivePanel::CapsuleMap;
    Ok(())
}

fn handle_boss_radar(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut reader = msg.reader();
    let open = reader.read_bool()?;
    let count = usize::from(reader.read_u16()?);
    if count > reader.remaining() / 8 {
        return Err(ProtocolError::InvalidFrame(
            "invalid boss radar location count",
        ));
    }
    let mut locations = Vec::with_capacity(count);
    let mut timers_supported = false;
    for waiting in [false, true] {
        let count = if waiting {
            if reader.remaining() == 0 {
                break;
            }
            if reader.read_u8()? != 2 {
                return Err(ProtocolError::InvalidFrame("unknown radar extension"));
            }
            timers_supported = true;
            let timers = usize::from(reader.read_u16()?);
            if timers > reader.remaining() / 12 {
                return Err(ProtocolError::InvalidFrame("invalid boss respawn count"));
            }
            timers
        } else {
            count
        };
        for _ in 0..count {
            let boss = reader.read_utf()?;
            let map = reader.read_utf()?;
            let zone = reader.read_i16()?;
            let variants = reader.read_utf()?;
            let search_key =
                crate::text_edit::search_key(&format!("{boss} {variants} {map} khu {zone}"));
            let respawn_secs = if waiting {
                Some(
                    u32::try_from(reader.read_i32()?)
                        .map_err(|_| ProtocolError::InvalidFrame("negative respawn time"))?,
                )
            } else {
                None
            };
            locations.push(crate::state::BossRadarLocation {
                portrait: None,
                boss,
                map,
                zone,
                variants,
                search_key,
                respawn_secs,
            });
        }
    }
    if reader.remaining() != 0 {
        // An optional third section follows the timer rows. Reject a partial
        // list before committing, so portraits cannot shift to a different boss.
        if !timers_supported || reader.read_u8()? != 3 || reader.remaining() != 2 * locations.len()
        {
            return Err(ProtocolError::InvalidFrame("invalid boss radar portraits"));
        }
        for location in &mut locations {
            let id = reader.read_i16()?;
            location.portrait = (id > 0).then_some(id);
        }
    }
    state.boss_radar_pending = None;
    if !state.map.is_loading && (open || state.active_panel == ActivePanel::BossRadar) {
        state.boss_radar_received = Some(crate::clock::Instant::now());
        state.boss_radar_timers_supported = timers_supported;
        state.boss_radar_locations = locations;
        state.item_dialog_open = false;
        state.active_panel = ActivePanel::BossRadar;
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn boss_radar_snapshot_is_searchable_and_refresh_cannot_reopen_a_closed_panel() {
    let mut state = GameState::new("radar".to_owned(), 14445);
    let command = nro_protocol::Command::BOSS_RADAR.0;
    let mut writer = nro_protocol::MessageWriter::new();
    writer.write_bool(true);
    writer.write_u16(1);
    writer.write_utf("Tiểu đội sát thủ").unwrap();
    writer.write_utf("Đảo Gurư").unwrap();
    writer.write_i16(3);
    writer.write_utf("Đội trưởng").unwrap();
    let packet = writer.into_message(command);
    handle_boss_radar(&mut state, &packet).unwrap();
    assert_eq!(state.active_panel, ActivePanel::BossRadar);
    let location = &state.boss_radar_locations[0];
    assert_eq!(location.zone, 3);
    assert!(location.search_key.contains("dao guru khu 3"));
    assert!(location.search_key.contains("doi truong"));
    assert!(handle_boss_radar(&mut state, &Message::new(command, vec![1, 0, 10])).is_err());
    assert_eq!(state.boss_radar_locations.len(), 1);

    state.active_panel = ActivePanel::None;
    handle_boss_radar(&mut state, &Message::new(command, vec![0, 0, 0])).unwrap();
    assert_eq!(state.active_panel, ActivePanel::None);
}

#[cfg(test)]
#[test]
fn boss_radar_timer_extension_is_validated_before_replacing_the_snapshot() {
    let mut state = GameState::new("radar".to_owned(), 14445);
    let packet = |seconds: Option<i32>| {
        let mut out = nro_protocol::MessageWriter::new();
        out.write_bool(true);
        out.write_u16(0);
        out.write_u8(2);
        out.write_u16(1);
        out.write_utf("Broly").unwrap();
        out.write_utf("Làng Aru").unwrap();
        out.write_i16(7);
        out.write_utf("Super Broly").unwrap();
        if let Some(n) = seconds {
            out.write_i32(n);
        }
        out.into_message(nro_protocol::Command::BOSS_RADAR.0)
    };
    handle_boss_radar(&mut state, &packet(Some(63))).unwrap();
    assert!(state.boss_radar_timers_supported);
    let last = state.boss_radar_received;
    assert!(last.is_some());
    for invalid in [None, Some(-1)] {
        assert!(handle_boss_radar(&mut state, &packet(invalid)).is_err());
        assert_eq!(state.boss_radar_received, last);
        assert_eq!(state.boss_radar_locations[0].respawn_secs, Some(63));
    }
    handle_boss_radar(
        &mut state,
        &Message::new(nro_protocol::Command::BOSS_RADAR.0, vec![0, 0, 0]),
    )
    .unwrap();
    assert!(!state.boss_radar_timers_supported);
    assert!(state.boss_radar_locations.is_empty());
}

#[cfg(test)]
#[test]
fn boss_radar_portraits_follow_live_and_waiting_rows_atomically() {
    let mut state = GameState::new("radar".into(), 14445);
    let packet = |icons: &[i16]| {
        let mut out = nro_protocol::MessageWriter::new();
        out.write_bool(true);
        for (index, name) in ["Broly", "Cooler"].into_iter().enumerate() {
            if index == 1 {
                out.write_u8(2);
            }
            out.write_u16(1);
            out.write_utf(name).unwrap();
            out.write_utf("Rừng Bamboo").unwrap();
            out.write_i16(1);
            out.write_utf("").unwrap();
            if index == 1 {
                out.write_i32(42);
            }
        }
        out.write_u8(3);
        for icon in icons {
            out.write_i16(*icon);
        }
        out.into_message(nro_protocol::Command::BOSS_RADAR.0)
    };
    handle_boss_radar(&mut state, &packet(&[2893, 3145])).unwrap();
    for bad in [&[3145][..], &[3145, 2893, 3777][..]] {
        assert!(handle_boss_radar(&mut state, &packet(bad)).is_err());
    }
    assert_eq!(state.boss_radar_locations[0].portrait, Some(2893));
    assert_eq!(state.boss_radar_locations[1].portrait, Some(3145));
    handle_boss_radar(&mut state, &packet(&[-1, 0])).unwrap();
    assert!(
        state
            .boss_radar_locations
            .iter()
            .all(|row| row.portrait.is_none())
    );
}

#[cfg(test)]
#[test]
fn own_pet_preview_uses_off_map_appearance_and_prefers_live_actor_parts() {
    use nro_domain::PlayerId;

    let mut state = GameState::new("preview".to_owned(), 14445);
    state.player.id = 102;
    state.pet.loaded = true;
    state.pet.avatar = 1457;
    state.pet.sync_parts_from_equipment(&state.item_templates);
    assert_eq!(state.pet_preview_parts(), Some((1458, 1459, 1460)));

    let foreign_appearance = nro_services::encode_pet_appearance(PlayerId(-103), 40, 41, 42);
    crate::character_visuals::handle_body(&mut state, &foreign_appearance).unwrap();
    assert_eq!(state.pet_preview_parts(), Some((1458, 1459, 1460)));

    let appearance = nro_services::encode_pet_appearance(PlayerId(-102), 50, 51, 52);
    crate::character_visuals::handle_body(&mut state, &appearance).unwrap();
    assert_eq!(state.pet_preview_parts(), Some((50, 51, 52)));
    assert!(state.remote_players.is_empty());

    state.remote_players.insert(
        -102,
        RemotePlayer {
            id: -102,
            name: "$Đệ tử".to_owned(),
            head: 60,
            body: 61,
            leg: 62,
            ..Default::default()
        },
    );
    assert_eq!(state.pet_preview_parts(), Some((60, 61, 62)));
}

#[cfg(test)]
#[test]
fn boss_classification_excludes_the_actual_companion_presence_packet() {
    use nro_domain::{PlayerId, Position};
    let mut state = GameState::new("companion".to_owned(), 14445);
    let companion = nro_world::WorldCompanion::new(
        PlayerId(-102), PlayerId(102), Position { x: 100, y: 200 }, 0, 1, 2, 3,
    ).unwrap();
    let packet = nro_services::encode_companion_presence(&companion).unwrap().with_wide_stats();
    handle_player_join(&mut state, &packet).unwrap();
    let pet = &state.remote_players[&-102];
    assert_eq!((&*pet.name, pet.max_hp), ("$", 500_000));
    assert!(pet.is_pet_actor());
    assert!(!pet.is_boss_actor());
    assert!(RemotePlayer { id: -1, name: "Broly".to_owned(), ..Default::default() }.is_boss_actor());
}

/// Port of `Controller.cs:1110-1142` (`case -76`).
fn handle_achievements(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_i8()?;
    if action == 0 {
        let count = r.read_i8()?;
        if count <= 0 {
            return Ok(());
        }
        let mut entries = Vec::with_capacity(count as usize);
        for index in 0..count as usize {
            let info1 = format!("{}. {}", index + 1, r.read_utf()?);
            let info2 = r.read_utf()?;
            let money = r.read_i16()?;
            let finished = r.read_bool()?;
            let received = r.read_bool()?;
            entries.push(AchievementEntry {
                info1,
                info2,
                money,
                finished,
                received,
            });
        }
        if r.remaining() != 0 {
            return Err(ProtocolError::InvalidFrame("trailing achievement bytes"));
        }
        state.achievements = entries;
        state.active_panel = ActivePanel::Achievements;
    } else if action == 1 {
        let index = usize::from(r.read_u8()?);
        if let Some(entry) = state.achievements.get_mut(index) {
            entry.received = true;
        }
    }
    Ok(())
}

/// Port of `nro-services::consignment::encode_consignment_page` (cmd `-100`).
fn handle_consignment_page(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let tab = usize::from(r.read_u8()?);
    let max_page = r.read_u8()?;
    let page = r.read_u8()?;
    let count = usize::from(r.read_u8()?);
    let mut offers = Vec::with_capacity(count);
    for _ in 0..count {
        let template_id = r.read_i16()?;
        let mut offer = ShopOffer {
            template_id,
            quantity: 1,
            head: -1,
            body: -1,
            leg: -1,
            bag: -1,
            ..Default::default()
        };
        if template_id == -1 {
            offers.push(offer);
            continue;
        }
        offer.listing_id = r.read_i16()?;
        offer.gold_cost = r.read_i64()?;
        offer.gem_cost = r.read_i64()?;
        offer.buy_type = r.read_i8()?;
        offer.quantity = i64::from(r.read_i32()?);
        offer.is_own = r.read_i8()? != 0;
        let opt_count = usize::from(r.read_u8()?);
        let mut options = Vec::with_capacity(opt_count);
        for _ in 0..opt_count {
            options.push(ItemOptionValue {
                option_id: read_option_id(&mut r)?,
                param: r.read_u16()?,
            });
        }
        offer.options = options;
        offer.is_new = r.read_u8()? != 0;
        if r.read_u8()? != 0 {
            offer.head = r.read_i16()?;
            offer.body = r.read_i16()?;
            offer.leg = r.read_i16()?;
            offer.bag = r.read_i16()?;
        }
        offers.push(offer);
    }
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame(
            "trailing consignment page data",
        ));
    }
    if let Some(shop) = state.shop.as_mut() {
        if let Some(shop_tab) = shop.tabs.get_mut(tab) {
            shop_tab.page_count = max_page;
            shop_tab.offers = offers;
        }
    }
    if let Some(slot) = state.consignment_pages.get_mut(tab) {
        *slot = page;
    }
    Ok(())
}

/// Dispatches cmd `127`: sub `4` -> Aura (`character_visuals::handle_aura`), sub `0..=3` -> Radar (`RadarScr`).
fn handle_radar_or_aura(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut peek = msg.reader();
    let sub = peek.read_u8()?;
    if sub == 4 {
        return crate::character_visuals::handle_aura(state, msg);
    }
    let mut r = msg.reader();
    let _ = r.read_u8()?;
    match sub {
        0 => {
            let count = r.read_i16()?;
            if count < 0 {
                return Err(ProtocolError::InvalidFrame("negative radar card count"));
            }
            let mut cards = Vec::with_capacity(count as usize);
            for _ in 0..count {
                let id = r.read_i16()?;
                let icon_id = r.read_i16()?;
                let rank = r.read_i8()?;
                let amount = r.read_u8()?;
                let max_amount = r.read_u8()?;
                let portrait = match r.read_u8()? {
                    0 => RadarPortrait::Mob(r.read_i16()?),
                    1 => RadarPortrait::Character {
                        head: r.read_i16()?,
                        body: r.read_i16()?,
                        leg: r.read_i16()?,
                        bag: r.read_i16()?,
                    },
                    _ => return Err(ProtocolError::InvalidFrame("unknown radar card type")),
                };
                let name = r.read_utf()?;
                let info = r.read_utf()?;
                let level = r.read_i8()?;
                let active = r.read_u8()? != 0;
                let opt_count = usize::from(r.read_u8()?);
                let mut options = Vec::with_capacity(opt_count);
                for _ in 0..opt_count {
                    let option_id = read_option_id(&mut r)?;
                    let param = r.read_i16()?;
                    let required_level = r.read_u8()?;
                    options.push(RadarCardOption {
                        option_id,
                        param,
                        required_level,
                    });
                }
                cards.push(RadarCardEntry {
                    id,
                    icon_id,
                    rank,
                    amount,
                    max_amount,
                    portrait,
                    name,
                    info,
                    level,
                    active,
                    options,
                });
            }
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame(
                    "trailing radar collection bytes",
                ));
            }
            state.radar_cards = cards;
            state.active_panel = ActivePanel::Radar;
        }
        1 => {
            let id = r.read_i16()?;
            let active = r.read_u8()? != 0;
            if let Some(card) = state.radar_cards.iter_mut().find(|c| c.id == id) {
                card.active = active;
            }
        }
        2 => {
            let id = r.read_i16()?;
            let level = r.read_i8()?;
            if let Some(card) = state.radar_cards.iter_mut().find(|c| c.id == id) {
                card.level = level;
            }
        }
        3 => {
            let id = r.read_i16()?;
            let amount = r.read_u8()?;
            let max_amount = r.read_u8()?;
            if let Some(card) = state.radar_cards.iter_mut().find(|c| c.id == id) {
                card.amount = amount;
                card.max_amount = max_amount;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Port of `ClientInput` (`cmd -125`) matching `nro-services::input_packets::encode_input_form`.
fn handle_typed_input(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let title = r.read_utf()?;
    let count = usize::from(r.read_u8()?);
    let mut fields = Vec::with_capacity(count);
    for _ in 0..count {
        let label = r.read_utf()?;
        let kind = r.read_i8()?;
        fields.push(TypedInputField {
            label,
            kind,
            value: String::new(),
        });
    }
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing typed input bytes"));
    }
    if !fields.is_empty() {
        // Exact C# Controller2.cs:776 & ClientInput.switchToMe(): dismiss chat / NPC menu when opening ClientInput
        state.chat_input_open = false;
        state.item_dialog_open = false;
        state.dismiss_npc_dialog();
        state.typed_input = Some(TypedInputForm {
            title,
            fields,
            active_field: 0,
            submit_action: Default::default(),
        });
    }
    Ok(())
}

/// Port of `Combine` (`cmd -81`) matching `nro-services::npc_packets::encode_*combine*`.
fn handle_combine(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_u8()?;
    match action {
        0 => {
            let info_text = r.read_utf()?;
            let top_text = r.read_utf()?;
            let npc_id = if r.remaining() >= 2 {
                r.read_i16()?
            } else {
                21
            };
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame("trailing combine open bytes"));
            }
            state.combine = CombineState {
                forge: crate::crystal_forge::Forge {
                    mode: crate::crystal_forge::Mode::from_tab(npc_id, &info_text, &top_text),
                    ..Default::default()
                },
                info_text,
                top_text,
                npc_id,
                selected_bag_slots: Vec::new(),
                last_result: None,
            };
            state.active_panel = ActivePanel::Combine;
        }
        1 => {
            let count = r.read_i8()?;
            if count < 0 {
                return Err(ProtocolError::InvalidFrame("negative combine item count"));
            }
            let mut slots = Vec::with_capacity(count as usize);
            for _ in 0..count {
                slots.push(r.read_i8()?);
            }
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame("trailing combine info bytes"));
            }
            state.combine.selected_bag_slots = slots;
        }
        2 => {
            crate::crystal_forge::manual_result(state, true);
            state.combine.last_result = Some("Nâng cấp thành công!".to_owned());
            state.push_log("Nâng cấp thành công!");
        }
        3 => {
            crate::crystal_forge::manual_result(state, false);
            state.combine.last_result = Some("Nâng cấp thất bại!".to_owned());
            state.push_log("Nâng cấp thất bại!");
        }
        6 => {
            let _source_icon = r.read_i16()?;
            let _reward_icon = r.read_i16()?;
            state.push_log("Đã mở vật phẩm nhận phần thưởng!");
        }
        11 => {
            let summary = r.read_utf()?;
            let detail = r.read_utf()?;
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame(
                    "trailing auto crystal result bytes",
                ));
            }
            state.combine.last_result = Some(summary.clone());
            let handled = crate::crystal_forge::finish(state, &summary, &detail);
            state.combine.selected_bag_slots.retain(|&slot| {
                usize::try_from(slot)
                    .ok()
                    .and_then(|index| state.player.inventory.get(index))
                    .and_then(Option::as_ref)
                    .is_some_and(|item| item.quantity > 0)
            });
            let text = if detail.is_empty() {
                summary
            } else {
                format!("{summary}\n{detail}")
            };
            state.push_log(text.clone());
            if !handled {
                state.modal_notice = Some(text);
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn crystal_npc_menus_and_wire_result_return_to_ba_hat_mit() {
    use crate::crystal_forge::{self as forge, Mode, Phase};
    use nro_domain::NpcTemplateId;
    use nro_protocol::MessageWriter;
    use nro_services::{encode_combine_info, encode_npc_menu, encode_open_tab_combine};

    let mut state = GameState::new("offline".into(), 14445);
    state.map.map_id = 5;
    let npc = NpcTemplateId(21);
    let open = encode_open_tab_combine(
        "Vào hành trang\nChọn 1 trang bị có lỗ Sao Pha Lê",
        "Ta sẽ phù phép\ncho trang bị của ngươi\ntrở nên mạnh mẽ",
        npc,
    ).unwrap();
    handle_combine(&mut state, &open).unwrap();
    assert_eq!(state.combine.forge.mode, Some(Mode::Insert));
    let open = encode_open_tab_combine(
        "Vào hành trang\nChọn trang bị",
        "Ta sẽ phù phép\ncho trang bị của ngươi\ntrở thành trang bị pha lê",
        npc,
    ).unwrap();
    handle_combine(&mut state, &open).unwrap();
    assert_eq!(state.combine.forge.mode, Some(Mode::Drill));
    state.item_templates.insert(650, crate::state::ItemTemplate::default());
    state.player.inventory = vec![Some(ItemEntry {
        template_id: 650,
        quantity: 1,
        ..Default::default()
    })];
    state.combine.selected_bag_slots = vec![0];
    forge::preview(&mut state, true).unwrap();
    handle_combine(&mut state, &encode_combine_info(&[0]).unwrap()).unwrap();
    let prompt = encode_npc_menu(npc,
        "Áo Hủy Diệt\n1 ô Sao Pha Lê\nTỉ lệ thành công: 70%\nCần 5000000 vàng",
        ["Nâng cấp\n1 ngọc\nx100 lần", "Nâng cấp\n1 ngọc\nx10 lần",
         "Nâng cấp\n1 ngọc", "Từ chối", "Auto\nđập đồ"],
    ).unwrap();
    handle_npc_menu(&mut state, &prompt).unwrap();
    assert_eq!(forge::step(&mut state).unwrap().payload, vec![0, 21, 4]);
    let menu = encode_npc_menu(npc, "Chọn số lỗ sao muốn đập\nAuto dừng khi đạt mốc",
        ["1 sao", "2 sao", "Từ chối"]).unwrap();
    handle_npc_menu(&mut state, &menu).unwrap();
    assert_eq!(state.active_panel, ActivePanel::Combine);
    assert!(state.npc_dialog.is_none());
    forge::choose_goal(&mut state, 1);
    assert_eq!(forge::step(&mut state).unwrap().payload, vec![0, 21, 0]);

    state.active_panel = ActivePanel::None;
    state.player.inventory[0].as_mut().unwrap().options.push(ItemOptionValue {
        option_id: 107, param: 1,
    });
    let mut result = MessageWriter::new();
    result.write_u8(11);
    result.write_utf("Đạt mốc · 1/1 lỗ · 1 lần").unwrap();
    result.write_utf("Đã dùng 5000000 vàng và 1 ngọc.").unwrap();
    handle_combine(&mut state, &result.into_message(-81)).unwrap();
    assert_eq!(state.active_panel, ActivePanel::Combine);
    assert!(state.modal_notice.is_none());
    assert!(matches!(state.combine.forge.phase, Phase::Ready));
    assert_eq!(state.combine.selected_bag_slots, vec![0]);
    assert!(state.combine.forge.status.contains("Đạt mốc"));
}

#[cfg(test)]
#[test]
fn auto_crystal_result_uses_the_game_notice_and_clears_consumed_slot() {
    use nro_protocol::MessageWriter;

    let mut state = GameState::new("offline".to_owned(), 14445);
    let mut opening = MessageWriter::new();
    opening.write_u8(0);
    opening.write_utf("Ép sao").unwrap();
    opening.write_utf("Bà Hạt Mít").unwrap();
    opening.write_i16(21);
    handle_combine(&mut state, &opening.into_message(-81)).unwrap();
    state.player.inventory = vec![
        Some(ItemEntry {
            quantity: 1,
            ..Default::default()
        }),
        None,
    ];
    state.combine.selected_bag_slots = vec![0, 1];

    let mut result = MessageWriter::new();
    result.write_u8(11);
    result.write_utf("Đã ép 2/2 sao").unwrap();
    result.write_utf("Đạt mốc. Dùng 2 viên.").unwrap();
    handle_combine(&mut state, &result.into_message(-81)).unwrap();
    assert_eq!(state.combine.selected_bag_slots, vec![0]);
    assert_eq!(state.combine.last_result.as_deref(), Some("Đã ép 2/2 sao"));
    assert_eq!(
        state.modal_notice.as_deref(),
        Some("Đã ép 2/2 sao\nĐạt mốc. Dùng 2 viên.")
    );
}

/// Port of `CombatFlag` (`cmd -103`) matching `nro-services::player_packets::encode_combat_flag_*`.
fn handle_combat_flag(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_u8()?;
    match action {
        0 => {
            let count = usize::from(r.read_u8()?);
            let mut flags = Vec::with_capacity(count);
            for idx in 0..count {
                let template_id = r.read_i16()?;
                let opt_count = usize::from(r.read_u8()?);
                let mut options = Vec::with_capacity(opt_count);
                for _ in 0..opt_count {
                    let option_id = u16::from(r.read_u8()?);
                    let param = r.read_i16()?.max(0) as u16;
                    options.push(ItemOptionValue { option_id, param });
                }
                flags.push(CombatFlagOption {
                    index: i8::try_from(idx).unwrap_or(i8::MAX),
                    template_id,
                    options,
                });
            }
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame(
                    "trailing combat flag menu bytes",
                ));
            }
            state.combat_flags = flags;
            state.active_panel = ActivePanel::CombatFlag;
        }
        1 => {
            let entity_id = r.read_i32()?;
            let flag = r.read_i8()?;
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame(
                    "trailing combat flag entity bytes",
                ));
            }
            if entity_id == state.player.id {
                state.player.flag = flag;
            } else if let Some(remote) = state.remote_players.get_mut(&entity_id) {
                remote.flag = flag;
            }
        }
        2 => {
            let flag = r.read_i8()?;
            let icon_id = r.read_i16()?;
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame(
                    "trailing combat flag icon bytes",
                ));
            }
            state.combat_flag_icons.insert(flag, icon_id);
        }
        _ => {}
    }
    Ok(())
}

#[test]
fn combat_flag_packet_for_pet_minus_one_updates_only_the_pet() {
    let mut state = GameState::new("offline".to_owned(), 14445);
    state.player.id = 1;
    state.player.flag = 8;
    state.remote_players.insert(-1, RemotePlayer { id: -1, flag: 8, ..Default::default() });
    let packet = Message::new(-103, vec![1, 255, 255, 255, 255, 0]);
    handle_combat_flag(&mut state, &packet).unwrap();
    assert_eq!(state.player.flag, 8);
    assert_eq!(state.remote_players[&-1].flag, 0);
}

/// Port of `PlayerMenu` (`cmd -79`) matching `nro-services::player_packets::encode_player_menu`.
fn handle_player_menu(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let player_id = r.read_i32()?;
    let power = r.read_i64()?;
    let caption = r.read_utf()?;
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing player menu bytes"));
    }
    state.player_menu = Some(PlayerMenuState {
        player_id,
        power,
        caption,
    });
    state.active_panel = ActivePanel::PlayerMenu;
    Ok(())
}

/// Port of Mabư egg status (`cmd -122`) matching `nro-services::npc_packets::encode_mabu_egg_status`.
fn handle_mabu_egg_status(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let npc_id = r.read_i16()?;
    let active = r.read_u8()?;
    let image_id = r.read_i16()?;
    let _unknown = r.read_u8()?;
    let remaining_seconds = r.read_i32()?;
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame(
            "trailing mabu egg status bytes",
        ));
    }
    if active != 0 {
        state.mabu_egg = Some(MabuEggInfo {
            npc_id,
            image_id,
            remaining_seconds,
            updated_at: Instant::now(),
        });
        // On first incubation the existing home snapshot did not include the egg NPC.
        if npc_id == 50
            && state.map.map_id == 21 + i32::from(state.player.gender)
            && !state.map.npcs.iter().any(|npc| npc.template_id == 50)
        {
            let index = state.map.npcs.iter().map(|npc| npc.index).max().map_or(0, |i| i + 1);
            state.map.npcs.push(NpcEntity {
                index,
                x: 700,
                y: 339,
                template_id: 50,
                avatar: image_id,
                ..Default::default()
            });
        }
    } else {
        state.mabu_egg = None;
    }
    Ok(())
}

/// Port of Mabư egg removal (`cmd -117` sub `101`) matching `nro-services::npc_packets::encode_mabu_egg_removed`.
fn handle_mabu_egg_or_misc(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    if r.remaining() >= 1 && r.read_u8()? == 101 {
        state.mabu_egg = None;
    }
    Ok(())
}

/// Port of `ItemTime` (`-106`: icon_id + remaining seconds).
fn handle_item_time(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let icon_id = r.read_i16()?;
    let secs = i32::from(r.read_i16()?);
    if secs <= 0 {
        state.item_times.retain(|entry| entry.icon_id != icon_id);
        return Ok(());
    }
    let now = crate::clock::Instant::now();
    if let Some(existing) = state
        .item_times
        .iter_mut()
        .find(|entry| entry.icon_id == icon_id)
    {
        existing.duration_secs = secs;
        existing.updated_at = now;
    } else {
        state.item_times.push(crate::state::ItemTimeEntry {
            icon_id,
            duration_secs: secs,
            updated_at: now,
        });
    }
    Ok(())
}

/// Port of `Controller.cs:143-165` (`case 65`: `GameScr.textTime`).
fn handle_text_time(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let id = r.read_i8()?;
    let text = r.read_utf()?;
    let secs = i32::from(r.read_i16()?);
    if secs == 0 {
        state.text_times.retain(|entry| entry.id != id);
        return Ok(());
    }
    let now = crate::clock::Instant::now();
    if let Some(existing) = state.text_times.iter_mut().find(|entry| entry.id == id) {
        existing.text = text;
        existing.duration_secs = secs;
        existing.updated_at = now;
    } else {
        state.text_times.push(crate::state::TextTimeEntry {
            id,
            text,
            duration_secs: secs,
            updated_at: now,
        });
    }
    Ok(())
}

/// Port of Mabư battle / event progress bar (`cmd -115`) matching `nro-services::npc_packets::encode_mabu_battle_*`.
fn handle_event_progress_bar(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let label = r.read_utf()?;
    let current = r.read_i16()?;
    let maximum = r.read_i16()?.max(1);
    let style = if r.remaining() >= 2 { r.read_i16()? } else { 0 };
    if r.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trailing event bar bytes"));
    }
    state.event_bar = Some(EventProgressBar {
        label,
        current,
        maximum,
        style,
    });
    Ok(())
}

/// Port of `Controller.cs:629-733` (`case -86`).
fn handle_trade(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_i8()?;
    match action {
        0 => {
            let player_id = r.read_i32()?;
            // Never switch the person behind a visible Accept button.
            if state.trade.partner_id.is_none() && state.trade.pending_invite_from.is_none() {
                state.trade = TradeState {
                    pending_invite_from: Some(player_id),
                    invite_received_at: Some(Instant::now()),
                    ..TradeState::default()
                };
                crate::trade::poll_invite(state);
            }
        }
        1 => {
            let partner_id = r.read_i32()?;
            let partner_name = crate::trade::player_name(state, partner_id);
            state.trade = TradeState {
                partner_id: Some(partner_id),
                partner_name,
                ..TradeState::default()
            };
            state.active_panel = ActivePanel::Trade;
        }
        2 => {
            let slot = r.read_i8()?;
            state.trade.my_items.retain(|(idx, _)| *idx != slot);
        }
        5 => {}
        6 => {
            let partner_gold = r.read_i64()?;
            let count = usize::from(r.read_u8()?);
            let mut items = Vec::with_capacity(count);
            for slot in 0..count {
                let template_id = r.read_i16()?;
                let quantity = r.read_i64()?;
                let opt_count = usize::from(r.read_u8()?);
                let mut options = Vec::with_capacity(opt_count);
                for _ in 0..opt_count {
                    let option_id = read_option_id(&mut r)?;
                    let param = r.read_u16()?;
                    options.push(ItemOptionValue { option_id, param });
                }
                items.push(ItemEntry {
                    slot,
                    template_id,
                    quantity,
                    info: String::new(),
                    content: String::new(),
                    options,
                });
            }
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame("trailing trade lock bytes"));
            }
            if state.trade.partner_id.is_some() {
                state.trade.partner_locked = true;
                state.trade.partner_gold = partner_gold;
                state.trade.partner_items = items;
            }
        }
        7 => crate::trade::clear(state),
        _ => return Err(ProtocolError::InvalidFrame("unknown trade action")),
    }
    Ok(())
}

/// Port of `Controller.cs:981-1044` (`case -80`).
fn handle_friends(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_i8()?;
    match action {
        0 => {
            let count = usize::from(r.read_u8()?);
            let mut list = Vec::with_capacity(count);
            for _ in 0..count {
                let id = r.read_i32()?;
                let head = r.read_i16()?;
                let head_icon = r.read_i16()?;
                let body = r.read_i16()?;
                let leg = r.read_i16()?;
                let bag = i16::from(r.read_u8()?);
                let name = r.read_utf()?;
                let online = r.read_bool()?;
                let power_text = r.read_utf()?;
                list.push(SocialContact {
                    id,
                    head,
                    head_icon,
                    body,
                    leg,
                    bag,
                    name,
                    power_text,
                    online,
                });
            }
            if r.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame("trailing friend list bytes"));
            }
            state.friends = list;
            state.active_panel = ActivePanel::Friends;
        }
        2 => {
            let id = r.read_i32()?;
            state.friends.retain(|f| f.id != id);
        }
        3 => {
            let id = r.read_i32()?;
            let online = r.read_bool()?;
            if let Some(friend) = state.friends.iter_mut().find(|f| f.id == id) {
                friend.online = online;
            }
        }
        _ => return Err(ProtocolError::InvalidFrame("unknown friend action")),
    }
    Ok(())
}

/// Port of `Controller.cs:1045-1074` (`case -99`).
fn handle_enemies(state: &mut GameState, msg: &Message) -> Result<(), ProtocolError> {
    let mut r = msg.reader();
    let action = r.read_i8()?;
    if action == 0 {
        let count = usize::from(r.read_u8()?);
        let mut list = Vec::with_capacity(count);
        for _ in 0..count {
            let id = r.read_i32()?;
            let head = r.read_i16()?;
            let head_icon = r.read_i16()?;
            let body = r.read_i16()?;
            let leg = r.read_i16()?;
            let bag = r.read_i16()?;
            let name = r.read_utf()?;
            let power_text = r.read_utf()?;
            let online = r.read_bool()?;
            list.push(SocialContact {
                id,
                head,
                head_icon,
                body,
                leg,
                bag,
                name,
                power_text,
                online,
            });
        }
        if r.remaining() != 0 {
            return Err(ProtocolError::InvalidFrame("trailing enemy list bytes"));
        }
        state.enemies = list;
        state.active_panel = ActivePanel::Enemies;
    }
    Ok(())
}

#[cfg(test)]
#[path = "secondary_panel_tests.rs"]
mod secondary_panel_tests;

#[cfg(test)]
mod skill_panel_tests {
    use super::*;
    use nro_protocol::MessageWriter;

    fn shortcut_packet(name: &str, values: &[i8], length: i32) -> Message {
        let mut writer = MessageWriter::new();
        writer.write_u8(61);
        writer.write_utf(name).unwrap();
        writer.write_i32(length);
        for value in values {
            writer.write_i8(*value);
        }
        writer.into_message(-30)
    }

    #[test]
    fn keyboard_shortcuts_restore_from_server_echo_without_reordering_skills() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.skills = [2, 9]
            .map(|template_id| LearnedSkill {
                template_id,
                ..Default::default()
            })
            .to_vec();
        let values = [9, -1, -1, -1, -1, -1, -1, -1, -1, 2];
        handle_subcommand(&mut state, &shortcut_packet("KSkill", &values, 10)).unwrap();
        assert_eq!(state.player.skill_shortcut(0), Some(1));
        assert_eq!(state.player.skill_shortcut(1), None);
        assert_eq!(state.player.skill_shortcut(9), Some(0));
        assert_eq!(state.player.selected_skill, 0);
        let original = state.player.skill_shortcuts;
        handle_subcommand(&mut state, &shortcut_packet("OSkill", &[2; 10], 10)).unwrap();
        assert_eq!(state.player.skill_shortcuts, original);
        handle_subcommand(&mut state, &shortcut_packet("KSkill", &[], 0)).unwrap();
        assert!(state.player.skill_shortcuts.is_none());
        assert_eq!(state.player.skill_shortcut(0), Some(0));
    }

    #[test]
    fn malformed_shortcut_echo_does_not_partially_replace_the_existing_mapping() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.skill_shortcuts = Some([Some(2); crate::state::SKILL_SHORTCUT_COUNT]);
        let original = state.player.skill_shortcuts;
        for packet in [
            shortcut_packet("KSkill", &[9], 10),
            shortcut_packet("KSkill", &[], -1),
        ] {
            assert!(handle_subcommand(&mut state, &packet).is_err());
            assert_eq!(state.player.skill_shortcuts, original);
        }
        handle_subcommand(&mut state, &shortcut_packet("KSkill", &[9; 12], 12)).unwrap();
        assert_eq!(
            state.player.skill_shortcuts,
            Some([Some(9); crate::state::SKILL_SHORTCUT_COUNT])
        );
    }

    #[test]
    fn skill_bootstrap_preserves_server_order_and_descriptions() {
        let mut writer = MessageWriter::new();
        writer.write_u8(7);
        writer.write_u8(1);
        writer.write_u8(0);
        writer.write_u8(1);
        writer.write_utf("Trái Đất").unwrap();
        writer.write_u8(2);
        for id in [9, 2] {
            writer.write_u8(id);
            writer.write_utf(&format!("Kỹ năng {id}")).unwrap();
            writer.write_i8(7);
            writer.write_i8(1);
            writer.write_i8(1);
            writer.write_i16(i16::from(id));
            writer.write_utf("Sát thương: #").unwrap();
            writer.write_utf("Mô tả kỹ năng từ máy chủ").unwrap();
            writer.write_u8(1);
            writer.write_i16(i16::from(id) * 10);
            writer.write_u8(1);
            writer.write_i64(1000);
            writer.write_i16(15);
            writer.write_i32(500);
            writer.write_i16(60);
            writer.write_i16(40);
            writer.write_u8(1);
            writer.write_i16(100);
            writer.write_i16(0);
            writer.write_utf("Cấp 1").unwrap();
        }
        let mut state = GameState::new("offline".to_owned(), 14445);
        handle_not_map(
            &mut state,
            &mut AssetStore::discover(2),
            &mut NetworkSession::new(),
            &writer.into_message(-28),
        )
        .unwrap();
        assert_eq!(state.skill_templates[&(0, 9)].order, 0);
        assert_eq!(state.skill_templates[&(0, 2)].order, 1);
        assert_eq!(
            state.skill_templates[&(0, 9)].description,
            "Mô tả kỹ năng từ máy chủ"
        );
        assert_eq!(state.skill_templates[&(0, 2)].levels[0].damage, 100);
    }

    #[test]
    fn player_stats_retain_the_potential_gains_used_by_the_native_skill_rows() {
        let mut writer = MessageWriter::new();
        for value in [100, 200, 10, 300, 400, 250, 350] {
            writer.write_i64(value);
        }
        writer.write_i8(5);
        for gain in [20, 20, 1] {
            writer.write_u8(gain);
        }
        writer.write_i64(123);
        writer.write_i64(12);
        writer.write_i8(3);
        writer.write_i64(12345);
        writer.write_i16(100);
        writer.write_i64(2);
        writer.write_i8(1);
        let mut state = GameState::new("offline".to_owned(), 14445);
        handle_player_stats(&mut state, &writer.into_message(-42)).unwrap();
        assert_eq!(state.player.potential_gains, [20, 20, 1]);
        assert_eq!(state.player.damage_point_cost, 100);
        assert_eq!(state.player.def_base, 2);
        assert_eq!(state.player.potential, 12345);
    }

    #[test]
    fn proficiency_update_does_not_replace_or_upgrade_the_learned_skill() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.skills.push(LearnedSkill {
            skill_id: 151,
            template_id: 24,
            point: 2,
            cooldown_ms: 1000,
            ..Default::default()
        });
        let mut writer = MessageWriter::new();
        writer.write_u8(62);
        writer.write_i16(151);
        writer.write_i8(0);
        writer.write_i16(425);
        handle_subcommand(&mut state, &writer.into_message(-30)).unwrap();
        assert_eq!(state.player.skills.len(), 1);
        assert_eq!(state.player.skills[0].cur_exp, 425);
        assert_eq!(state.player.skills[0].point, 2);
        assert_eq!(state.player.skills[0].cooldown_ms, 1000);
    }

    #[test]
    fn intrinsic_and_activity_updates_fill_the_skill_panel_without_changing_tabs() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.active_panel = ActivePanel::Skills;
        let mut writer = MessageWriter::new();
        writer.write_u8(0);
        writer.write_i16(568);
        writer.write_utf("Sát thương tăng 10%").unwrap();
        let mut assets = AssetStore::discover(2);
        let mut network = NetworkSession::new();
        dispatch_server_message(
            &mut state,
            &mut assets,
            &mut network,
            &writer.into_message(112),
        );
        let mut writer = MessageWriter::new();
        writer.write_i32(123);
        dispatch_server_message(
            &mut state,
            &mut assets,
            &mut network,
            &writer.into_message(-97),
        );
        assert_eq!(state.player.intrinsic_icon, 568);
        assert_eq!(state.player.intrinsic_description, "Sát thương tăng 10%");
        assert_eq!(state.player.activity_points, 123);
        assert_eq!(state.active_panel, ActivePanel::Skills);
    }
}

#[cfg(test)]
mod login_tests {
    use super::*;
    use crate::login::LoginStage;

    #[test]
    fn failed_login_keeps_the_server_message_and_allows_immediate_retry() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.login.waiting_since = Some(Instant::now());
        state.modal_notice = Some("Mật khẩu không đúng".to_owned());
        dispatch_server_message(
            &mut state,
            &mut AssetStore::discover(2),
            &mut NetworkSession::new(),
            &Message::new(-102, vec![0]),
        );
        assert_eq!(state.screen, ScreenMode::Login);
        assert_eq!(state.login.stage, LoginStage::Credentials);
        assert!(!state.login.waiting());
        assert_eq!(state.modal_notice.as_deref(), Some("Mật khẩu không đúng"));
    }

    #[test]
    fn registration_prompt_and_create_prompt_release_the_wait_dialog() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let mut assets = AssetStore::discover(2);
        let mut net = NetworkSession::new();
        state.login.waiting_since = Some(Instant::now());
        dispatch_server_message(
            &mut state,
            &mut assets,
            &mut net,
            &Message::new(42, vec![1]),
        );
        assert_eq!(state.login.stage, LoginStage::Registration);
        assert_eq!(state.login.registration[2], "1990");
        assert!(!state.login.waiting());
        state.login.waiting_since = Some(Instant::now());
        dispatch_server_message(&mut state, &mut assets, &mut net, &Message::new(2, vec![]));
        assert_eq!(state.screen, ScreenMode::CreateChar);
        assert!(!state.login.waiting());
        assert!(!state.login.creating_character);
    }

    #[test]
    fn guest_response_does_not_overwrite_the_saved_account_in_memory() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.login.offline_preview = true;
        state.username = "saved-test-user".to_owned();
        state.password = "saved-test-pass".to_owned();
        let mut writer = nro_protocol::MessageWriter::new();
        writer.write_utf("guest-generated-by-server").unwrap();
        dispatch_server_message(
            &mut state,
            &mut AssetStore::discover(2),
            &mut NetworkSession::new(),
            &writer.into_message(-101),
        );
        assert_eq!(state.username, "saved-test-user");
        assert_eq!(state.password, "saved-test-pass");
        assert_eq!(state.login.guest_username, "guest-generated-by-server");
        assert!(state.login.is_guest);
        assert!(state.login.waiting());
    }

    #[test]
    fn registration_success_waits_for_auto_login_instead_of_showing_failure() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.username = "testuser".to_owned();
        state.password = "testpass".to_owned();
        dispatch_server_message(
            &mut state,
            &mut AssetStore::discover(2),
            &mut NetworkSession::new(),
            &Message::new(-102, vec![1]),
        );
        assert!(state.login.waiting());
        assert!(state.modal_notice.is_none());
    }

    #[test]
    fn pickup_notification_filter_only_notifies_3s_and_above_and_excludes_currencies() {
        // Dragon Balls 1s, 2s, 3s notify
        assert!(should_notify_item_pickup(
            14,
            Some(12),
            "Ngọc Rồng 1 sao",
            ""
        ));
        assert!(should_notify_item_pickup(
            15,
            Some(12),
            "Ngọc Rồng 2 sao",
            ""
        ));
        assert!(should_notify_item_pickup(
            16,
            Some(12),
            "Ngọc Rồng 3 sao",
            ""
        ));
        // Dragon Balls 4s, 5s, 6s, 7s are suppressed
        assert!(!should_notify_item_pickup(
            17,
            Some(12),
            "Ngọc Rồng 4 sao",
            ""
        ));
        assert!(!should_notify_item_pickup(
            18,
            Some(12),
            "Ngọc Rồng 5 sao",
            ""
        ));
        assert!(!should_notify_item_pickup(
            19,
            Some(12),
            "Ngọc Rồng 6 sao",
            ""
        ));
        assert!(!should_notify_item_pickup(
            20,
            Some(12),
            "Ngọc Rồng 7 sao",
            ""
        ));
        // Gold, Gems, Ruby, Xu Chill are suppressed
        assert!(!should_notify_item_pickup(76, Some(9), "Vàng", ""));
        assert!(!should_notify_item_pickup(77, Some(10), "Ngọc xanh", ""));
        assert!(!should_notify_item_pickup(861, Some(34), "Hồng ngọc", ""));
        assert!(!should_notify_item_pickup(999, Some(27), "Xu Chill", ""));
        // Normal equipment / rare drops still notify
        assert!(should_notify_item_pickup(555, Some(0), "Áo Thần Linh", ""));
    }

    #[test]
    fn add_tnsm_packet_updates_power_potential_and_spawns_green_fly_text() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.x = 200;
        state.player.y = 300;
        let mut writer = nro_protocol::MessageWriter::new();
        writer.write_i8(2);
        writer.write_i64(564_342);
        dispatch_server_message(
            &mut state,
            &mut AssetStore::discover(2),
            &mut NetworkSession::new(),
            &writer.into_message(-3),
        );
        assert_eq!(state.player.power, 564_342);
        assert_eq!(state.player.potential, 564_342);
        assert_eq!(state.fly_texts.len(), 1);
        assert_eq!(state.fly_texts[0].text, "+564.342");
        assert_eq!(state.fly_texts[0].color, crate::combat::FlyTextColor::Green);
    }

    #[test]
    fn currency_update_tracks_positive_gold_deltas_after_initial_sync() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let mut assets = AssetStore::discover(2);
        let mut net = NetworkSession::new();

        // First currency packet initializes baseline balance without counting existing gold as farm gain.
        let send_currency = |state: &mut GameState,
                             assets: &mut AssetStore,
                             net: &mut NetworkSession,
                             gold: i64| {
            let mut w = nro_protocol::MessageWriter::new();
            w.write_i64(gold);
            w.write_i64(100);
            w.write_i64(50);
            dispatch_server_message(state, assets, net, &w.into_message(6));
        };

        send_currency(&mut state, &mut assets, &mut net, 5_000_000_000);
        assert_eq!(state.player.gold, 5_000_000_000);
        assert_eq!(state.farm_stats.gold_gained, 0);

        // Picking up +45,000 gold via CMD 6 increments farm_stats.gold_gained.
        send_currency(&mut state, &mut assets, &mut net, 5_000_045_000);
        assert_eq!(state.player.gold, 5_000_045_000);
        assert_eq!(state.farm_stats.gold_gained, 45_000);

        // Spending gold does not reduce farm_stats.gold_gained.
        send_currency(&mut state, &mut assets, &mut net, 5_000_000_000);
        assert_eq!(state.farm_stats.gold_gained, 45_000);

        // Subsequent ME_LOAD_INFO (-30 sub 4) gold gain also accumulates accurately.
        let mut w = nro_protocol::MessageWriter::new();
        w.write_u8(4);
        w.write_i64(5_000_025_000);
        w.write_i64(100);
        w.write_i64(1000);
        w.write_i64(1000);
        w.write_i64(50);
        dispatch_server_message(&mut state, &mut assets, &mut net, &w.into_message(-30));
        assert_eq!(state.farm_stats.gold_gained, 70_000);
    }

    #[test]
    fn my_clan_packet_parses_chat_pea_and_join_request_messages_without_trailing_bytes() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let mut assets = AssetStore::discover(2);
        let mut net = NetworkSession::new();

        let mut w = nro_protocol::MessageWriter::new();
        w.write_i32(7);
        w.write_utf("CuongBro Clan").unwrap();
        w.write_utf("Chill").unwrap();
        w.write_u8(5);
        w.write_utf("50000").unwrap();
        w.write_utf("cuongngu").unwrap();
        w.write_u8(1); // curr_member
        w.write_u8(10); // max_member
        w.write_u8(0); // my_role = Bang chủ
        w.write_i32(12); // clan_point
        w.write_u8(1); // level
        // 1 member
        w.write_i32(45);
        w.write_i16(64);
        w.write_i16(-1);
        w.write_i16(65);
        w.write_i16(66);
        w.write_utf("cuongngu").unwrap();
        w.write_u8(0);
        w.write_utf("50.00K").unwrap();
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(12);
        w.write_i32(12);
        w.write_i32(1_700_000_000);
        // 3 messages: type 2 (join request), type 1 (pea), type 0 (chat)
        w.write_u8(3);
        // type 2: join request (NO receive/max/is_new bytes!)
        w.write_u8(2);
        w.write_i32(101);
        w.write_i32(99);
        w.write_utf("Super Kame (10.00K)").unwrap();
        w.write_u8(255);
        w.write_i32(123_456);
        // type 1: pea request
        w.write_u8(1);
        w.write_i32(100);
        w.write_i32(45);
        w.write_utf("cuongngu").unwrap();
        w.write_u8(0);
        w.write_i32(123_455);
        w.write_u8(1);
        w.write_u8(5);
        w.write_u8(1);
        // type 0: clan chat
        w.write_u8(0);
        w.write_i32(99);
        w.write_i32(45);
        w.write_utf("cuongngu").unwrap();
        w.write_u8(0);
        w.write_i32(123_454);
        w.write_utf("Xin chào!").unwrap();
        w.write_u8(0);
        // trailing next_level_exp
        w.write_i32(20);

        dispatch_server_message(&mut state, &mut assets, &mut net, &w.into_message(-53));
        let clan = state.clan.my_clan.expect("my_clan should parse cleanly");
        assert_eq!(clan.id, 7);
        assert_eq!(clan.next_level_exp, 20);
        assert_eq!(clan.messages.len(), 3);
        assert_eq!(clan.messages[0].msg_type, 2);
        assert_eq!(clan.messages[0].id, 101);
        assert_eq!(clan.messages[0].player_name, "Super Kame (10.00K)");
        assert_eq!(clan.messages[1].msg_type, 1);
        assert_eq!(clan.messages[1].receive, 1);
        assert_eq!(clan.messages[1].max_cap, 5);
        assert_eq!(clan.messages[2].msg_type, 0);
        assert_eq!(clan.messages[2].text, "Xin chào!");
    }

    #[test]
    fn finishing_sub_task_and_new_main_task_summon_flying_guide_pet() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let mut assets = AssetStore::discover(2);
        let mut net = NetworkSession::new();

        let make_task_msg = |task_id: i16, index: i8, name: &str, subs: &[(&str, &str)]| {
            let mut w = nro_protocol::MessageWriter::new();
            w.write_i16(task_id);
            w.write_i8(index);
            w.write_utf(name).unwrap();
            w.write_utf("Chi tiết nhiệm vụ").unwrap();
            w.write_u8(subs.len() as u8);
            for &(sub_name, notify) in subs {
                w.write_utf(sub_name).unwrap();
                w.write_i8(-1);
                w.write_i16(0);
                w.write_utf(notify).unwrap();
            }
            w.write_i16(0);
            for _ in subs {
                w.write_i16(5);
            }
            w.into_message(40)
        };

        // 1. Initial login task load does NOT pop the guide pet unexpectedly.
        let initial = make_task_msg(
            1,
            0,
            "Nhiệm vụ tập luyện[1]",
            &[
                ("Đánh ngã 5 mộc nhân", ""),
                ("Đi đến Làng Aru", ""),
                ("Báo cáo với Ông Gôhan", "Chúc mừng bạn, giờ hãy quay về báo cáo với Ông Gôhan"),
            ],
        );
        dispatch_server_message(&mut state, &mut assets, &mut net, &initial);
        assert!(state.info_guide.active_text.is_none());

        // 2. Completing sub-task 0 (cmd 41) swoops guide pet down with sub_name fallback (notify empty).
        state.info_guide.enqueue("Nhận được 100 vàng".to_owned());
        dispatch_server_message(&mut state, &mut assets, &mut net, &Message::new(41, Vec::new()));
        assert_eq!(state.task.as_ref().unwrap().index, 1);
        assert!(state.info_guide.is_visible());
        assert!(state.info_guide.active_is_task);
        let text1 = state.info_guide.active_text.as_deref().unwrap();
        assert!(text1.contains("Nhiệm vụ tiếp theo"), "{text1}");
        assert!(text1.contains("Đi đến Làng Aru"), "{text1}");

        // 3. Completing sub-task 1 (cmd 41) queues notify text from sub-task 2.
        dispatch_server_message(&mut state, &mut assets, &mut net, &Message::new(41, Vec::new()));
        assert_eq!(state.task.as_ref().unwrap().index, 2);
        let queued = &state.info_guide.queue.back().unwrap().0;
        assert!(
            queued.contains("Chúc mừng bạn, giờ hãy quay về báo cáo với Ông Gôhan"),
            "{queued}"
        );

        // 4. Advancing to new main task (cmd 40) announces the new mission name + first sub-task.
        state.info_guide = crate::state::InfoGuideState::default();
        let next_main = make_task_msg(
            2,
            0,
            "Nhiệm vụ thu thập[2]",
            &[("Thu thập 10 đùi gà", "Thu thập 10 đùi gà")],
        );
        dispatch_server_message(&mut state, &mut assets, &mut net, &next_main);
        assert!(state.info_guide.is_visible());
        let text_main = state.info_guide.active_text.as_deref().unwrap();
        assert!(text_main.contains("Nhiệm vụ mới: Nhiệm vụ thu thập"), "{text_main}");
        assert!(text_main.contains("Thu thập 10 đùi gà"), "{text_main}");
    }
}
