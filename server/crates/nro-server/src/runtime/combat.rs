use super::{
    ClanInstanceKind, RuntimeHandler, SessionPlayerOwner, SessionState, TREASURE_MAP_ITEM_ID,
    combat_event_zone, unix_time_millis, unix_time_nanos, update_live_ranking_stats, update_pet_hp,
    update_player, update_player_hp, update_player_mp, update_player_vitals,
};
use crate::{
    boss_rewards::{
        BossDropOwner, BossPetReward, BossRewardContext, BossRewardOutcome,
        roll_boss_rewards_with_rate,
    },
    live_ops::LiveDropSource,
    logging::{self, Level},
};
use nro_content::LegacyBossCatalog;
use nro_domain::{
    ItemTemplateId, LegacyItemTimeEffect, PetStatus, PlayerId, PlayerSnapshot, Position,
    SkillTemplateId, van_hon_phien,
};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    MobDropContext, MobDropPlacement, MobProgressionModifiers, MobProgressionSource,
    TaskProgressUpdate, add_enemy, advance_encounter_tau_pay_pay_task, advance_kill_boss_task,
    advance_kill_mob_task,
    advance_kill_player_task, apply_mob_progression as apply_mob_progression_service,
    apply_pet_mob_progression as apply_pet_mob_progression_service, encode_flag_bag,
    encode_have_pet, encode_item_body_update, encode_main_task, encode_next_sub_task,
    encode_notice, encode_pet_detail, encode_pet_information, encode_player_appearance,
    encode_player_aura, encode_player_hp,
    encode_player_mp, encode_player_speed, encode_player_stats, encode_power_potential_gain,
    encode_targeted_world_response, encode_zone_chat,
};
use nro_world::{PlayerCombatAction, PlayerCombatAuthorization, PlayerCombatStateUpdate};
use nro_world::{WorldCommand, WorldError, WorldEvent, WorldResponse, ZoneKey};
use std::{
    collections::{HashMap, HashSet},
    net::SocketAddr,
};

fn record_van_hon_phien_kill(player: &mut super::ActivePlayerSession, by_pet: bool) -> Option<i32> {
    let equipment = if by_pet {
        &mut player.pet.as_mut()?.equipment
    } else {
        &mut player.equipment
    };
    let banner = van_hon_phien::equipped_banner_mut(equipment)?;
    let before = van_hon_phien::kill_count(banner);
    if before >= van_hon_phien::MAX_KILLS {
        return None;
    }
    let after = van_hon_phien::record_kill(banner);
    if after <= before {
        return None;
    }
    if after >= van_hon_phien::MAX_KILLS {
        van_hon_phien::try_evolve_to_nhan_hoang_co(banner);
    }
    player.dirty_generation = player.dirty_generation.wrapping_add(1);
    Some(after)
}

fn mob_farm_drop_quantity(
    template_id: ItemTemplateId,
    quantity: i32,
    remaining_coins: &mut i32,
) -> Option<i32> {
    if template_id != nro_services::mob_farm::CHILL_COIN_TEMPLATE_ID {
        return Some(quantity);
    }
    let quantity = quantity.clamp(0, *remaining_coins);
    *remaining_coins -= quantity;
    (quantity > 0).then_some(quantity)
}

pub(super) struct CapturedCombatContext {
    pub(super) authorization: PlayerCombatAuthorization,
    pub(super) combat_state: PlayerCombatStateUpdate,
    pub(super) selected_skill: Option<SkillTemplateId>,
}

impl CapturedCombatContext {
    pub(super) fn player_id(&self) -> PlayerId {
        self.authorization.source_authorization().source_owner().0
    }
}

pub(super) fn boss_hunt_reward_notice(boss_name: &str) -> Option<Message> {
    encode_notice(&format!(
        "Bạn đã Đã tiêu diệt được {boss_name} và nhận 1 điểm săn boss"
    ))
    .ok()
}

impl RuntimeHandler {
    pub(super) fn capture_combat_context(&self, session_id: u64) -> Option<CapturedCombatContext> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        let SessionState::Active(player) = sessions.get(&session_id)? else {
            return None;
        };
        let actor = player.player_publication.actor.as_ref()?;
        let source = actor.publication.as_ref()?;
        if source.source_owner().1 != session_id
            || !source.authorizes(
                player.id,
                ZoneKey {
                    map_id: player.map_id,
                    zone_id: player.zone_id,
                },
                actor,
            )
        {
            return None;
        }
        let authorization = source.capture_combat_authorization()?;
        let now_ms = unix_time_millis();
        let stamina = if player.item_time.auto_training_active(now_ms) {
            player.stamina.max(1000)
        } else {
            player.stamina
        };
        Some(CapturedCombatContext {
            authorization,
            selected_skill: player.selected_skill,
            combat_state: PlayerCombatStateUpdate {
                effects: Self::combat_effects(player, now_ms),
                stamina,
                technique: player.combat_technique_bonuses_at(now_ms),
                core: player.intrinsic.technique.core,
                activation_sets: player.activation_set_bonuses(),
            },
        })
    }

    pub(crate) fn handle_attack_mob(&self, session: SessionContext, mob_index: i8) -> Vec<Message> {
        let Some(context) = self.capture_combat_context(session.id) else {
            return Vec::new();
        };
        let player_id = context.player_id();
        match self.anti_cheat.check_attack(session.id, player_id) {
            crate::runtime::anti_cheat::AttackCheckResult::Allow => {}
            crate::runtime::anti_cheat::AttackCheckResult::Drop => return Vec::new(),
            crate::runtime::anti_cheat::AttackCheckResult::Kick => {
                self.kick_session(session.id, "Phát hiện spam tấn công bất thường.");
                return Vec::new();
            }
        }
        let command = WorldCommand::AttackMobWithState {
            player_id,
            mob_index: i16::from(mob_index),
            combat_state: context.combat_state,
        };
        context
            .authorization
            .authorize(command)
            .map_or_else(Vec::new, |action| self.execute_combat(session, action))
    }

    pub(crate) fn handle_attack_player(
        &self,
        session: SessionContext,
        target_id: i32,
    ) -> Vec<Message> {
        let Some(context) = self.capture_combat_context(session.id) else {
            return Vec::new();
        };
        let attacker_id = context.player_id();
        match self.anti_cheat.check_attack(session.id, attacker_id) {
            crate::runtime::anti_cheat::AttackCheckResult::Allow => {}
            crate::runtime::anti_cheat::AttackCheckResult::Drop => return Vec::new(),
            crate::runtime::anti_cheat::AttackCheckResult::Kick => {
                self.kick_session(session.id, "Phát hiện spam tấn công bất thường.");
                return Vec::new();
            }
        }
        let command = if context.selected_skill == Some(SkillTemplateId(7)) {
            WorldCommand::ExecuteSkillNotFocus {
                player_id: attacker_id,
                template_id: SkillTemplateId(7),
                status: 0,
                target_id: Some(PlayerId(i64::from(target_id))),
                aim: None,
                combat_state: context.combat_state,
            }
        } else {
            WorldCommand::AttackPlayerWithState {
                attacker_id,
                target_id: PlayerId(i64::from(target_id)),
                combat_state: context.combat_state,
            }
        };
        context
            .authorization
            .authorize(command)
            .map_or_else(Vec::new, |action| self.execute_combat(session, action))
    }

    #[allow(dead_code)]
    pub(crate) fn sync_player_combat_state(&self, session_id: u64, player_id: PlayerId) -> bool {
        let extracted = self.with_active_player(session_id, |player| {
            if player.id != player_id {
                return None;
            }
            let now_ms = unix_time_millis();
            let effects = Self::combat_effects(player, now_ms);
            let stamina = if player.item_time.auto_training_active(now_ms) {
                player.stamina.max(1000)
            } else {
                player.stamina
            };
            let technique = player.combat_technique_bonuses_at(now_ms);
            let core = player.intrinsic.technique.core;
            let activation_sets = player.activation_set_bonuses();
            let pet_sync = player.pet.as_ref().map(|pet| {
                (
                    player.charms.active_at(ItemTemplateId(522), now_ms),
                    nro_world::PetEquipmentEffects::from_equipment(&pet.equipment),
                )
            });
            Some((effects, stamina, technique, core, activation_sets, pet_sync))
        });
        let Some(Some((effects, stamina, technique, core, activation_sets, pet_sync))) = extracted
        else {
            return false;
        };
        let player_synced = match self.world.execute(WorldCommand::UpdatePlayerCombatState {
            player_id,
            effects,
            stamina,
        }) {
            Ok(_) => true,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "world",
                    "combat_state_sync_failed",
                    &[
                        ("player_id", player_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                false
            }
        };
        let technique_synced = match self.world.execute(WorldCommand::UpdatePlayerTechnique {
            player_id,
            technique,
            core,
            activation_sets,
        }) {
            Ok(_) => true,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "world",
                    "technique_state_sync_failed",
                    &[
                        ("player_id", player_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                false
            }
        };
        let pet_synced = if let Some((disciple_charm_active, equipment_effects)) = pet_sync {
            match self.world.execute(WorldCommand::UpdatePetCombatState {
                master_id: player_id,
                disciple_charm_active,
                equipment_effects,
            }) {
                Ok(_) | Err(WorldError::PetNotFound(_)) => true,
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "pet",
                        "pet_combat_state_sync_failed",
                        &[
                            ("player_id", player_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                    false
                }
            }
        } else {
            true
        };
        player_synced && technique_synced && pet_synced
    }

    pub(crate) fn sync_pet_combat_state(&self, player: &PlayerSnapshot) -> bool {
        let Some(pet) = player.pet.as_ref() else {
            return true;
        };
        match self.world.execute(WorldCommand::UpdatePetCombatState {
            master_id: player.id,
            disciple_charm_active: player
                .charms
                .active_at(ItemTemplateId(522), unix_time_millis()),
            equipment_effects: self.pet_equipment_effects_for(pet),
        }) {
            Ok(_) | Err(WorldError::PetNotFound(_)) => true,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "pet",
                    "pet_combat_state_sync_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                false
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn attach_mob_drops(
        &self,
        response: &mut WorldResponse,
    ) -> Vec<(u64, Vec<Message>)> {
        for update in &response.updates {
            let owner_id = match update.event {
                WorldEvent::MobDamaged {
                    player_id,
                    died: true,
                    ..
                } => player_id,
                WorldEvent::PetMobDamaged {
                    master_id,
                    died: true,
                    ..
                } => master_id,
                _ => continue,
            };
            self.record_clan_mob_kill(owner_id);
        }
        #[derive(Clone, Copy)]
        struct MobDeath {
            update_index: usize,
            owner_id: PlayerId,
            zone: ZoneKey,
            mob_index: i16,
            mob_template_id: nro_domain::MobTemplateId,
            mob_level: i8,
            mob_position: Position,
            killed_by_pet: bool,
        }

        let deaths = response
            .updates
            .iter()
            .enumerate()
            .filter_map(|(update_index, update)| match &update.event {
                WorldEvent::MobDamaged {
                    player_id,
                    zone,
                    mob_index,
                    mob_template_id,
                    mob_level,
                    mob_position,
                    died: true,
                    drops,
                    ..
                } if drops.is_empty() => Some(MobDeath {
                    update_index,
                    owner_id: *player_id,
                    zone: *zone,
                    mob_index: *mob_index,
                    mob_template_id: *mob_template_id,
                    mob_level: *mob_level,
                    mob_position: *mob_position,
                    killed_by_pet: false,
                }),
                WorldEvent::PetMobDamaged {
                    master_id,
                    zone,
                    mob_index,
                    mob_template_id,
                    mob_level,
                    mob_position,
                    died: true,
                    drops,
                    ..
                } if drops.is_empty() => Some(MobDeath {
                    update_index,
                    owner_id: *master_id,
                    zone: *zone,
                    mob_index: *mob_index,
                    mob_template_id: *mob_template_id,
                    mob_level: *mob_level,
                    mob_position: *mob_position,
                    killed_by_pet: true,
                }),
                _ => None,
            })
            .collect::<Vec<_>>();

        let mut personal_messages = Vec::new();
        for death in deaths {
            self.record_clan_instance_mob_death(death.zone, death.mob_index);
            let player_session = {
                let sessions = self.sessions.lock().expect("session state poisoned");
                sessions
                    .session_for_player(death.owner_id)
                    .and_then(|session_id| match sessions.get(&session_id) {
                        Some(SessionState::Active(player)) if player.id == death.owner_id => {
                            Some((session_id, player.as_ref().clone()))
                        }
                        _ => None,
                    })
            };
            let Some((session_id, player)) = player_session else {
                continue;
            };
            let now_ms = unix_time_millis();
            let account_active = self.session_account_active(session_id);
            let drop_seed = self.next_drop_entropy()
                ^ u64::from_le_bytes(death.owner_id.0.to_le_bytes())
                ^ u64::from(death.mob_index.unsigned_abs()).rotate_left(17);
            let player_luck = player.effective_luck_percent();
            let (live_item_drop_rate, live_activation_drop_rate) = {
                let lo = self.live_ops.read();
                (lo.item_drop_rate_percent, lo.activation_drop_rate_percent)
            };
            let outcome = nro_services::roll_mob_drops_with_rates(
                &self.catalog(),
                &player,
                MobDropContext {
                    map_id: death.zone.map_id,
                    mob_template_id: death.mob_template_id,
                    mob_index: death.mob_index,
                    owner_id: death.owner_id,
                    account_active,
                    killed_by_pet: death.killed_by_pet,
                    now_ms,
                    server_entropy: drop_seed,
                },
                player.effective_item_drop_rate(live_item_drop_rate),
                live_activation_drop_rate,
            );
            let has_option_110 =
                nro_services::killer_has_equipped_option(&player, death.killed_by_pet, 110);
            let ticket_active = player.item_time.legacy_effect_active(
                nro_domain::LegacyItemTimeEffect::EquipmentDropTicket,
                now_ms,
            );
            let mut live_drops = self.roll_live_drops_with_equipment_ticket(
                LiveDropSource::Mob,
                i32::from(death.mob_template_id.0),
                death.zone.map_id,
                u8::try_from(death.mob_level).unwrap_or(0),
                account_active,
                has_option_110,
                drop_seed,
                player_luck,
                ticket_active,
            );
            if self.noel.active(now_ms) {
                if death.mob_template_id.0==110{
                    if drop_seed%100==0{
                        live_drops.push(super::RolledLiveDrop{template_id:ItemTemplateId(if (drop_seed>>16)%2==0{745}else{1467}),quantity:1,options:Vec::new(),public:false});
                    }else if (drop_seed>>8)%4==0{
                        live_drops.push(super::RolledLiveDrop{template_id:ItemTemplateId(nro_data::noel::BAG),quantity:1,options:Vec::new(),public:false});
                    }
                }else{
                    super::noel::mob_drops(&player,now_ms,drop_seed,&mut live_drops);
                }
            }
            for drop in &mut live_drops {
                if self
                    .catalog()
                    .items
                    .get(&drop.template_id)
                    .is_some_and(|item| item.item_type == 9)
                {
                    let mut gold_multiplier =
                        100 + i128::from(player.clan_bonuses().mob_gold_percent);
                    let mut activation_gold = player.activation_set_bonuses().gold_drop_percent;
                    if let Some(pet) = &player.pet {
                        activation_gold =
                            activation_gold.max(pet.activation_set_bonuses().gold_drop_percent);
                    }
                    if activation_gold > 0 {
                        gold_multiplier += i128::from(activation_gold);
                    }
                    let quantity = i128::from(drop.quantity) * gold_multiplier / 100;
                    drop.quantity = i32::try_from(quantity).unwrap_or(i32::MAX);
                }
            }
            if let Some(mut gold) = self.roll_default_mob_gold(
                death.zone.map_id,
                death.mob_template_id,
                unix_time_nanos()
                    ^ u64::from_le_bytes(death.owner_id.0.to_le_bytes())
                    ^ u64::from(death.mob_index.unsigned_abs()).rotate_left(31),
            ) {
                gold.quantity = nro_services::mob_farm::boosted_mob_gold_quantity(
                    &player,
                    gold.quantity,
                    now_ms,
                );
                live_drops.push(gold);
            }
            if let Some(coin) = self.live_ops.mob_farm_rules().roll_chill_coin_drop(
                &self.catalog(),
                death.zone.map_id,
                death.mob_template_id,
                u8::try_from(
                    u32::from(self.chill_coin_drop_percent) * (100 + u32::from(player_luck)) / 100,
                )
                .unwrap_or(100)
                .min(100),
                drop_seed,
            ) {
                live_drops.push(super::RolledLiveDrop {
                    template_id: coin.template_id,
                    quantity: coin.quantity,
                    options: coin.options,
                    public: false,
                });
            }
            live_drops.extend(
                nro_services::test_game::roll_test_game_mob_drops(
                    self.test_game,
                    death.mob_template_id,
                    drop_seed,
                )
                .into_iter()
                .map(|drop| super::RolledLiveDrop {
                    template_id: drop.template_id,
                    quantity: drop.quantity,
                    options: drop.options,
                    public: false,
                }),
            );
            let reward_y = self
                .catalog()
                .maps
                .get(&death.zone.map_id)
                .and_then(|map| {
                    self.map_geometries
                        .load(death.zone.map_id, map.tile_id)
                        .ok()
                })
                .map_or(death.mob_position.y, |geometry| {
                    geometry.y_physic_in_top(death.mob_position.x, death.mob_position.y)
                });
            let reward_position = Position {
                x: death.mob_position.x.saturating_add(outcome.reward_x_offset),
                y: reward_y,
            };
            let mut spawned =
                Vec::with_capacity(outcome.drops.len().saturating_add(live_drops.len()));
            let mut remaining_coins = nro_services::mob_farm::MAX_CHILL_COINS_PER_MOB;
            for drop in outcome.drops {
                let Some(quantity) =
                    mob_farm_drop_quantity(drop.template_id, drop.quantity, &mut remaining_coins)
                else {
                    continue;
                };
                let position = match drop.placement {
                    MobDropPlacement::Reward => reward_position,
                    MobDropPlacement::Mob => death.mob_position,
                };
                match self.world.execute(WorldCommand::DropMapItem {
                    zone: death.zone,
                    template_id: drop.template_id,
                    quantity,
                    position,
                    owner: Some(death.owner_id),
                    options: drop.options,
                }) {
                    Ok(dropped) => spawned.extend(dropped.map_items),
                    Err(error) => logging::event(
                        Level::Warn,
                        "world",
                        "mob_drop_spawn_failed",
                        &[
                            ("player_id", death.owner_id.to_string()),
                            ("map_id", death.zone.map_id.to_string()),
                            ("mob_id", death.mob_template_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    ),
                }
            }
            for (index, drop) in live_drops.into_iter().enumerate() {
                let Some(quantity) =
                    mob_farm_drop_quantity(drop.template_id, drop.quantity, &mut remaining_coins)
                else {
                    continue;
                };
                let x_offset = i16::try_from(index).unwrap_or(i16::MAX).saturating_mul(15);
                match self.world.execute(WorldCommand::DropMapItem {
                    zone: death.zone,
                    template_id: drop.template_id,
                    quantity,
                    position: Position {
                        x: reward_position.x.saturating_add(x_offset),
                        y: reward_position.y,
                    },
                    owner: (!drop.public).then_some(death.owner_id),
                    options: drop.options,
                }) {
                    Ok(dropped) => spawned.extend(dropped.map_items),
                    Err(error) => logging::event(
                        Level::Warn,
                        "world",
                        "live_mob_drop_spawn_failed",
                        &[
                            ("player_id", death.owner_id.to_string()),
                            ("map_id", death.zone.map_id.to_string()),
                            ("mob_id", death.mob_template_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    ),
                }
            }
            if !spawned.is_empty() {
                match &mut response.updates[death.update_index].event {
                    WorldEvent::MobDamaged { drops, .. }
                    | WorldEvent::PetMobDamaged { drops, .. } => {
                        drops.extend(spawned.iter().cloned());
                    }
                    _ => {}
                }
                response.map_items.extend(spawned);
            }
            let notices = outcome
                .notices
                .into_iter()
                .filter_map(|notice| encode_notice(&notice).ok())
                .collect::<Vec<_>>();
            if !notices.is_empty() {
                personal_messages.push((session_id, notices));
            }
        }
        personal_messages
    }

    pub(crate) fn apply_boss_pet_reward(
        &self,
        session_id: u64,
        owner_id: PlayerId,
        reward: BossPetReward,
    ) -> Result<(PlayerSnapshot, WorldResponse, String, String), String> {
        let BossPetReward { pet, chat, notice } = reward;
        let (player, pet_response) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) else {
                return Err("Phiên người nhận phần thưởng không còn hoạt động".to_owned());
            };
            if active.id != owner_id {
                return Err("Người nhận phần thưởng boss không còn khớp phiên".to_owned());
            }
            let mut candidate = active.as_ref().clone();
            candidate.pet = Some(pet);
            candidate.refresh_derived_vitals();
            candidate
                .validate()
                .map_err(|error| format!("Đệ tử thưởng không hợp lệ: {error}"))?;
            let world_pet = self
                .world_pet_with_status(&candidate, PetStatus::Follow)
                .ok_or_else(|| "Không thể tạo thực thể đệ tử thưởng".to_owned())?;
            let actor_identity = world_pet.actor_identity();
            let pet_response = self
                .world
                .execute(WorldCommand::ReplacePetAndUpdateCombat {
                    pet: world_pet,
                    combat: Self::combat_stats(&candidate),
                })
                .map_err(|error| error.to_string())?;
            active.bind_pet_actor(actor_identity, &pet_response);
            **active = candidate.clone();
            (candidate, pet_response)
        };

        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .pet_fusions
            .remove(&session_id);
        Ok((player, pet_response, chat, notice))
    }

    pub(crate) fn attach_boss_drops(
        &self,
        response: &mut WorldResponse,
    ) -> Vec<(u64, Vec<Message>)> {
        self.attach_boss_drops_with_entropy(response, || self.next_drop_entropy())
    }

    #[allow(clippy::too_many_lines)]
    pub(super) fn attach_boss_drops_with_entropy(
        &self,
        response: &mut WorldResponse,
        mut next_entropy: impl FnMut() -> u64,
    ) -> Vec<(u64, Vec<Message>)> {
        #[derive(Clone, Copy)]
        struct BossDeath {
            owner_id: PlayerId,
            boss_id: i32,
            zone: ZoneKey,
            position: Position,
            phase_index: usize,
            killed_by_pet: bool,
        }

        let deaths = response
            .updates
            .iter()
            .filter_map(|update| match &update.event {
                WorldEvent::BossDamaged {
                    player_id,
                    boss_id,
                    zone,
                    boss_position,
                    phase_index,
                    died: true,
                    ..
                } => Some(BossDeath {
                    owner_id: *player_id,
                    boss_id: *boss_id,
                    zone: *zone,
                    position: *boss_position,
                    phase_index: *phase_index,
                    killed_by_pet: false,
                }),
                WorldEvent::PetBossDamaged {
                    master_id,
                    boss_id,
                    zone,
                    boss_position,
                    phase_index,
                    died: true,
                    ..
                } => Some(BossDeath {
                    owner_id: *master_id,
                    boss_id: *boss_id,
                    zone: *zone,
                    position: *boss_position,
                    phase_index: *phase_index,
                    killed_by_pet: true,
                }),
                WorldEvent::EggMinionKilledBoss {
                    owner_id,
                    boss_id,
                    zone,
                    boss_position,
                    phase_index,
                    ..
                } => Some(BossDeath {
                    owner_id: *owner_id,
                    boss_id: *boss_id,
                    zone: *zone,
                    position: *boss_position,
                    phase_index: *phase_index,
                    killed_by_pet: false,
                }),
                _ => None,
            })
            .collect::<Vec<_>>();
        if deaths.is_empty() {
            return Vec::new();
        }

        let legacy = LegacyBossCatalog::from_catalog(&self.catalog());
        let mut personal_messages = Vec::new();
        let mut credited_deaths = std::collections::HashSet::new();
        for death in deaths {
            if !credited_deaths.insert((death.boss_id, death.zone, death.phase_index)) {
                continue;
            }
            if super::martial_arts::is_arena_boss(death.boss_id) {
                self.scheduled.lock().expect("scheduled runtime state poisoned")
                    .martial_knockouts.insert((death.boss_id, death.owner_id));
                continue;
            }
            let instance_registration = self.instance_boss_registration(death.boss_id);
            let mabu_registration = self.mabu_boss_registration(death.boss_id);
            let mabu_reward = mabu_registration.is_some_and(|registration| {
                registration.canonical_id == -236 && registration.zone_id == death.zone.zone_id
            });
            self.record_clan_instance_boss_death(death.boss_id);
            if let Some(registration) = instance_registration
                && registration.kind == ClanInstanceKind::RedRibbon
                && registration.canonical_id == -4
                && registration.zone_id == death.zone.zone_id
            {
                self.credit_red_ribbon_clan_task(registration.clan_id, registration.zone_id);
            }
            let canonical_boss_id = self.canonical_instance_boss_id(death.boss_id);
            if canonical_boss_id == -163 {
                self.noel.mark_reindeer_death(death.boss_id, death.zone, unix_time_millis());
            }
            let player_session = {
                let sessions = self.sessions.lock().expect("session state poisoned");
                sessions
                    .session_for_player(death.owner_id)
                    .and_then(|session_id| match sessions.get(&session_id) {
                        Some(SessionState::Active(player)) if player.id == death.owner_id => {
                            Some((session_id, player.as_ref().clone()))
                        }
                        _ => None,
                    })
            };
            let Some((session_id, player)) = player_session else {
                continue;
            };
            let manifest = legacy
                .manifests()
                .iter()
                .copied()
                .chain([&crate::roaming_mabu::MANIFEST])
                .chain(crate::custom_world_bosses::ALL_MANIFESTS)
                .find(|manifest| manifest.legacy_id == canonical_boss_id);
            let now_ms = unix_time_millis();
            if let Some(manifest) = manifest {
                self.record_clan_boss_kill(death.owner_id, manifest, death.phase_index, now_ms);
            }
            let boss_seed = next_entropy()
                ^ u64::from_le_bytes(death.owner_id.0.to_le_bytes())
                ^ u64::from(canonical_boss_id.unsigned_abs()).rotate_left(21);
            let player_luck = player.effective_luck_percent();
            let item_drop_rate_percent =
                player.effective_item_drop_rate(self.live_ops.read().item_drop_rate_percent);
            let noel_active = self.noel.active(now_ms);
            let mut outcome = if death.boss_id == super::nightly_mabu::BOSS_ID {
                self.nightly_mabu_rewards(
                    death.boss_id,
                    death.zone,
                    death.phase_index,
                    boss_seed,
                    item_drop_rate_percent,
                )
            } else if canonical_boss_id == crate::roaming_mabu::BOSS_ID {
                crate::roaming_mabu::roll_rewards(
                    &self.catalog(),
                    death.phase_index,
                    boss_seed,
                    item_drop_rate_percent,
                )
            } else if crate::custom_world_bosses::is_custom_boss(canonical_boss_id) {
                crate::custom_world_bosses::roll_rewards(
                    &self.catalog(),
                    canonical_boss_id,
                    death.phase_index,
                    boss_seed,
                    item_drop_rate_percent,
                    !noel_active,
                    player.gender,
                )
            } else if mabu_reward {
                BossRewardOutcome::default()
            } else {
                manifest.map_or_else(BossRewardOutcome::default, |manifest| {
                    roll_boss_rewards_with_rate(
                        &self.catalog(),
                        &player,
                        manifest,
                        BossRewardContext {
                            owner_id: death.owner_id,
                            phase_index: death.phase_index,
                            killed_by_pet: death.killed_by_pet,
                            pumpkin_bonus: !noel_active,
                            now_ms,
                        },
                        item_drop_rate_percent,
                    )
                })
            };
            let mut live_drops = self.roll_live_drops_with_luck(
                LiveDropSource::Boss,
                canonical_boss_id,
                death.zone.map_id,
                0,
                self.session_account_active(session_id),
                false,
                boss_seed,
                player_luck,
            );
            if noel_active {
                // Also exclude duplicate seasonal capsules from configurable drop rules.
                let keep = |id: ItemTemplateId| {
                    id != nro_domain::santa_consumables::PUMPKIN_CAPSULE_TEMPLATE_ID
                        && id.0 != nro_data::noel::CAPSULE
                };
                outcome.drops.retain(|drop| keep(drop.template_id));
                live_drops.retain(|drop| keep(drop.template_id));
                if !crate::world_bosses::is_karin_or_training_boss(canonical_boss_id)
                    && manifest.is_none_or(|m| death.phase_index.checked_add(1) == Some(m.phases.len()))
                {
                    super::noel::boss_drops(canonical_boss_id, boss_seed, &mut live_drops);
                }
            }
            if manifest.is_none()
                && live_drops.is_empty()
                && outcome.drops.is_empty()
                && death.boss_id != super::nightly_mabu::BOSS_ID
            {
                logging::event(
                    Level::Warn,
                    "boss",
                    "boss_reward_manifest_missing",
                    &[("boss_id", canonical_boss_id.to_string())],
                );
            }
            if let Err(error) = self.live_ops.update_ranking_counter(death.owner_id.0, |stats| {
                update_live_ranking_stats(stats, &player);
                stats.boss_kills = stats.boss_kills.saturating_add(1);
            }) {
                logging::event(
                    Level::Warn,
                    "ranking",
                    "boss_kill_counter_failed",
                    &[("player_id", death.owner_id.to_string()), ("error", error)],
                );
            }
            let mut messages = Vec::new();
            if let Some(pet_reward) = outcome.pet_reward {
                match self.apply_boss_pet_reward(session_id, death.owner_id, pet_reward) {
                    Ok((rewarded_player, pet_response, chat, notice)) => {
                        response.updates.extend(pet_response.updates);
                        response.map_items.extend(pet_response.map_items);
                        match encode_pet_information(
                            &self.catalog(),
                            &rewarded_player,
                            self.client_version(session_id),
                        ) {
                            Ok(pet_messages) => messages.extend(pet_messages),
                            Err(error) => logging::event(
                                Level::Warn,
                                "protocol",
                                "boss_pet_information_failed",
                                &[
                                    ("player_id", death.owner_id.to_string()),
                                    ("error", error.to_string()),
                                ],
                            ),
                        }
                        messages.push(encode_have_pet(&rewarded_player));
                        messages.push(encode_player_stats(&rewarded_player));
                        if let Ok(message) =
                            encode_zone_chat(PlayerId(death.owner_id.0.saturating_neg()), &chat)
                        {
                            messages.push(message);
                        }
                        if let Ok(message) = encode_notice(&notice) {
                            messages.push(message);
                        }
                    }
                    Err(error) => {
                        logging::event(
                            Level::Warn,
                            "boss",
                            "boss_pet_reward_failed",
                            &[
                                ("player_id", death.owner_id.to_string()),
                                ("boss_id", death.boss_id.to_string()),
                                ("error", error.clone()),
                            ],
                        );
                        if let Ok(message) =
                            encode_notice(&format!("Không thể nhận đệ tử thưởng: {error}"))
                        {
                            messages.push(message);
                        }
                    }
                }
            }

            let reward_y = self
                .catalog()
                .maps
                .get(&death.zone.map_id)
                .and_then(|map| {
                    self.map_geometries
                        .load(death.zone.map_id, map.tile_id)
                        .ok()
                })
                .map_or(death.position.y, |geometry| {
                    geometry.y_physic_in_top(death.position.x, death.position.y)
                });

            let world_boss_100b_angel_drop = (canonical_boss_id
                == crate::custom_world_bosses::WORLD_BOSS_100B_ID
                && death.phase_index == 0)
                .then(|| {
                    let catalog = self.catalog();
                    outcome.drops.iter().find_map(|drop| {
                        (1048..=1062).contains(&drop.template_id.0).then(|| {
                            catalog
                                .items
                                .get(&drop.template_id)
                                .map_or("Trang bị Thiên Sứ", |t| t.name.as_str())
                                .to_owned()
                        })
                    })
                });
            for drop in outcome.drops {
                let position = Position {
                    x: death.position.x.saturating_add(drop.x_offset),
                    y: reward_y,
                };
                let owner = match drop.owner {
                    BossDropOwner::Killer => Some(death.owner_id),
                    BossDropOwner::Public => None,
                };
                match self.world.execute(WorldCommand::DropMapItem {
                    zone: death.zone,
                    template_id: drop.template_id,
                    quantity: drop.quantity,
                    position,
                    owner,
                    options: drop.options,
                }) {
                    Ok(dropped) => {
                        response.updates.extend(dropped.updates);
                        response.map_items.extend(dropped.map_items);
                    }
                    Err(error) => logging::event(
                        Level::Warn,
                        "world",
                        "boss_drop_spawn_failed",
                        &[
                            ("player_id", death.owner_id.to_string()),
                            ("boss_id", death.boss_id.to_string()),
                            ("map_id", death.zone.map_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    ),
                }
            }
            for (index, drop) in live_drops.into_iter().enumerate() {
                let x_offset = i16::try_from(index).unwrap_or(i16::MAX).saturating_mul(18);
                match self.world.execute(WorldCommand::DropMapItem {
                    zone: death.zone,
                    template_id: drop.template_id,
                    quantity: drop.quantity,
                    position: Position {
                        x: death.position.x.saturating_add(x_offset),
                        y: reward_y,
                    },
                    owner: (!drop.public).then_some(death.owner_id),
                    options: drop.options,
                }) {
                    Ok(dropped) => {
                        response.updates.extend(dropped.updates);
                        response.map_items.extend(dropped.map_items);
                    }
                    Err(error) => logging::event(
                        Level::Warn,
                        "world",
                        "live_boss_drop_spawn_failed",
                        &[
                            ("player_id", death.owner_id.to_string()),
                            ("boss_id", death.boss_id.to_string()),
                            ("map_id", death.zone.map_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    ),
                }
            }
            if mabu_reward {
                let percent = self
                    .scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned")
                    .mabu
                    .players
                    .get(&death.owner_id)
                    .map_or(0, |state| state.percent);
                let geometry = self.catalog().maps.get(&death.zone.map_id).and_then(|map| {
                    self.map_geometries
                        .load(death.zone.map_id, map.tile_id)
                        .ok()
                });
                let drops = super::mabu_progress::mabu_death_drops(
                    percent,
                    death.position,
                    |lower, upper| {
                        lower + (self.next_drop_entropy() % ((upper - lower + 1) as u64)) as i32
                    },
                    |origin_x, origin_y| {
                        geometry.as_ref().map_or(origin_y, |geometry| {
                            geometry.y_physic_in_top(origin_x, origin_y)
                        })
                    },
                );
                for (position, option) in drops {
                    match self.world.execute(WorldCommand::DropMapItem {
                        zone: death.zone,
                        template_id: ItemTemplateId(521),
                        quantity: 1,
                        position,
                        owner: Some(death.owner_id),
                        options: vec![option],
                    }) {
                        Ok(dropped) => {
                            response.updates.extend(dropped.updates);
                            response.map_items.extend(dropped.map_items);
                        }
                        Err(error) => logging::event(
                            Level::Warn,
                            "mabu",
                            "final_reward_drop_failed",
                            &[
                                ("player_id", death.owner_id.to_string()),
                                ("boss_id", death.boss_id.to_string()),
                                ("error", error.to_string()),
                            ],
                        ),
                    }
                }
            }
            if let Some(registration) = instance_registration {
                let instance_drops = match registration.kind {
                    ClanInstanceKind::RedRibbon => {
                        let seed = unix_time_nanos()
                            ^ u64::from(death.boss_id.unsigned_abs()).rotate_left(13);
                        let mut drops =
                            vec![(ItemTemplateId(16 + i16::try_from(seed % 4).unwrap_or(0)), 1)];
                        if registration.canonical_id == -6 {
                            drops.push((ItemTemplateId(TREASURE_MAP_ITEM_ID), 1));
                        }
                        drops
                    }
                    ClanInstanceKind::Treasure => vec![(ItemTemplateId(705), 1)],
                };
                for (index, (template_id, quantity)) in instance_drops.into_iter().enumerate() {
                    let x_offset = i16::try_from(index).unwrap_or(i16::MAX).saturating_mul(18);
                    match self.world.execute(WorldCommand::DropMapItem {
                        zone: death.zone,
                        template_id,
                        quantity,
                        position: Position {
                            x: death.position.x.saturating_add(x_offset),
                            y: reward_y,
                        },
                        owner: Some(death.owner_id),
                        options: Vec::new(),
                    }) {
                        Ok(dropped) => {
                            response.updates.extend(dropped.updates);
                            response.map_items.extend(dropped.map_items);
                        }
                        Err(error) => logging::event(
                            Level::Warn,
                            "instance",
                            "instance_boss_drop_failed",
                            &[
                                ("boss_id", death.boss_id.to_string()),
                                ("item_id", template_id.to_string()),
                                ("error", error.to_string()),
                            ],
                        ),
                    }
                }
            }
            messages.extend(
                outcome
                    .notices
                    .into_iter()
                    .filter_map(|notice| encode_notice(&notice).ok()),
            );
            if let Some(angel_name) = world_boss_100b_angel_drop {
                let announcement = if let Some(name) = angel_name {
                    format!(
                        "{} đã tiêu diệt Boss Thế Giới (100 tỷ HP) và nhận thêm {} SKH! Boss sẽ hồi sinh sau 30 phút.",
                        player.name, name
                    )
                } else {
                    format!(
                        "{} đã tiêu diệt Boss Thế Giới (100 tỷ HP)! Boss sẽ hồi sinh sau 30 phút.",
                        player.name
                    )
                };
                self.broadcast_system_notice(&announcement);
            }
            if !messages.is_empty() {
                personal_messages.push((session_id, messages));
            }
        }
        personal_messages
    }

    pub(crate) fn execute_combat(
        &self,
        session: SessionContext,
        action: PlayerCombatAction,
    ) -> Vec<Message> {
        let owner = SessionPlayerOwner::from_authorization(action.source_authorization());
        let actor_id = owner.player_id;
        let learned_before = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            if owner.session_id != session.id
                || sessions.current_owner_for_session(session.id).as_ref() != Some(&owner)
            {
                return Vec::new();
            }
            let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                return Vec::new();
            };
            player.skills.clone()
        };
        match self.world.execute(WorldCommand::PlayerCombatAction {
            action: action.clone(),
        }) {
            Ok(mut response) => {
                let mabu_hit_messages = self.apply_mabu_boss_hit_progress(&response);
                let drop_messages = self.attach_mob_drops(&mut response);
                let boss_drop_messages = self.attach_boss_drops(&mut response);
                self.filter_stale_combat_updates(&mut response);
                self.apply_world_response(&response);
                let banner_messages = self.apply_van_hon_phien_progress(&response);
                let mabu_kill_messages = self.apply_mabu_kill_progress(&response);
                self.apply_committed_skill_clock(&owner, &action, &learned_before);
                let mut task_messages = Vec::new();
                if let Some(message) = self.intrinsic_cooldown_message(&owner, &action) {
                    task_messages.push(message);
                }
                for reply in mabu_hit_messages.into_iter().chain(mabu_kill_messages) {
                    task_messages.extend(self.mabu_progress_reply_for_session(reply, session.id));
                }
                for (message_session, messages) in drop_messages {
                    if message_session == session.id {
                        task_messages.extend(messages);
                    } else {
                        self.send_session_messages(
                            message_session,
                            messages,
                            "mob_drop_notice_send_rejected",
                        );
                    }
                }
                for (message_session, messages) in banner_messages {
                    if message_session == session.id {
                        task_messages.extend(messages);
                    } else {
                        self.send_session_messages(
                            message_session,
                            messages,
                            "van_hon_phien_progress_send_rejected",
                        );
                    }
                }
                for (message_session, messages) in boss_drop_messages {
                    if message_session == session.id {
                        task_messages.extend(messages);
                    } else {
                        self.send_session_messages(
                            message_session,
                            messages,
                            "boss_drop_notice_send_rejected",
                        );
                    }
                }
                task_messages.extend(self.apply_technique_leech(session, actor_id, &response));
                task_messages.extend(self.apply_kill_mob_task(session, actor_id, &response));
                task_messages.extend(self.apply_kill_player_task(session, actor_id, &response));
                for (reward_session, reward_messages) in self.apply_boss_kill_reward(&response) {
                    if reward_session == session.id {
                        task_messages.extend(reward_messages);
                    } else {
                        self.send_session_messages(
                            reward_session,
                            reward_messages,
                            "boss_reward_send_rejected",
                        );
                    }
                }
                for (encounter_session, encounter_messages) in
                    self.apply_tau_pay_pay_encounter_progress(&response)
                {
                    if encounter_session == session.id {
                        task_messages.extend(encounter_messages);
                    } else {
                        self.send_session_messages(
                            encounter_session,
                            encounter_messages,
                            "tau_pay_pay_encounter_send_rejected",
                        );
                    }
                }
                task_messages.extend(self.apply_mob_progression_gain(session, actor_id, &response));
                for (pet_session, pet_messages) in self.apply_pet_mob_progression_gain(&response) {
                    if pet_session == session.id {
                        task_messages.extend(pet_messages);
                    } else {
                        self.send_session_messages(
                            pet_session,
                            pet_messages,
                            "pet_progression_send_rejected",
                        );
                    }
                }
                self.queue_boss_appearance_notices(&response);
                let dispatched = if response.updates.iter().any(|update| {
                    matches!(update.event, WorldEvent::PlayerSkillPointsChanged { .. })
                }) {
                    self.dispatch_skill_use_response(&response, &action)
                } else {
                    encode_targeted_world_response(&response)
                        .map(|messages| self.dispatch_targeted(messages))
                };
                self.spawn_broly_successor(&response);
                match dispatched {
                    Ok(()) => {
                        self.dispatch_player_deaths(&response);
                        task_messages
                            .extend(self.auto_pick_attracted_drops(session, actor_id, &response));
                        task_messages
                    }
                    Err(error) => {
                        logging::event(
                            Level::Warn,
                            "protocol",
                            "combat_response_failed",
                            &[
                                ("player_id", actor_id.to_string()),
                                ("error", error.to_string()),
                            ],
                        );
                        task_messages
                    }
                }
            }
            Err(nro_world::WorldError::SkillCharging) => Vec::new(),
            Err(nro_world::WorldError::StaminaExhausted) => {
                // Java silently ignores attacks when stamina is exhausted;
                // popup notices create modal dialogs that interrupt client auto-attack loops.
                Vec::new()
            }
            Err(nro_world::WorldError::BossWaitingTurn) => Self::notice(
                "Thành viên này chưa đến lượt tham chiến! Hãy hạ gục thành viên đang đấu trước.",
            ),
            Err(WorldError::Combat(nro_domain::CombatError::Cooldown { remaining_ms })) => {
                if action.non_focus_skill() == Some((SkillTemplateId(12), 8)) {
                    let reply = self.with_active_player(session.id, |player| {
                        let skill = self.active_skill(player, SkillTemplateId(12))?;
                        action.publish_if_current(|| {
                            vec![
                                encode_skill_cooldown(skill.spec.skill_id, remaining_ms),
                                encode_player_mp(player),
                            ]
                        })
                    });
                    return reply.flatten().unwrap_or_default();
                }
                // Java silently ignores attack packets received during cooldown.
                // A notice for each rejected packet interrupts auto-attack.
                Vec::new()
            }
            Err(error) => {
                logging::event(
                    Level::Info,
                    "combat",
                    "attack_rejected",
                    &[
                        ("player_id", actor_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Vec::new()
            }
        }
    }

    pub(crate) fn apply_technique_leech(
        &self,
        session: SessionContext,
        actor_id: PlayerId,
        response: &WorldResponse,
    ) -> Vec<Message> {
        let dealt_damage = response
            .updates
            .iter()
            .filter_map(|update| match &update.event {
                WorldEvent::MobDamaged {
                    player_id, damage, ..
                }
                | WorldEvent::BossDamaged {
                    player_id, damage, ..
                } if *player_id == actor_id => Some(*damage),
                WorldEvent::PlayerDamaged {
                    attacker_id: Some(attacker_id),
                    target_id,
                    damage,
                    ..
                } if *attacker_id == actor_id && *target_id != actor_id => Some(*damage),
                WorldEvent::PlayerPetDamaged {
                    attacker_id,
                    damage,
                    ..
                } if *attacker_id == actor_id => Some(*damage),
                _ => None,
            })
            .fold(0_i64, i64::saturating_add);
        if dealt_damage <= 0 {
            return Vec::new();
        }

        let changed = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            if player.id != actor_id || player.hp <= 0 {
                return Vec::new();
            }
            let bonuses = player.combat_technique_bonuses_at(unix_time_millis());
            let healing_bonus = i64::from(player.intrinsic.healing_bonus_percent().max(0));
            let hp_base = dealt_damage.saturating_mul(i64::from(bonuses.hp_leech_percent)) / 1_000;
            let mp_base = dealt_damage.saturating_mul(i64::from(bonuses.mp_leech_percent)) / 1_000;
            let hp_recovery = hp_base.saturating_add(hp_base.saturating_mul(healing_bonus) / 100);
            let mp_recovery = mp_base.saturating_add(mp_base.saturating_mul(healing_bonus) / 100);
            let hp_before = player.hp;
            let mp_before = player.mp;
            player.hp = player.hp.saturating_add(hp_recovery).min(player.max_hp);
            player.mp = player.mp.saturating_add(mp_recovery).min(player.max_mp);
            (
                (player.hp != hp_before),
                (player.mp != mp_before),
                player.as_ref().clone(),
            )
        };
        let (hp_changed, mp_changed, player) = changed;
        if !hp_changed && !mp_changed {
            return Vec::new();
        }
        let _ = self.world.execute(WorldCommand::UpdateCombat {
            player_id: actor_id,
            combat: Self::combat_stats(&player),
        });
        let mut messages = Vec::with_capacity(2);
        if hp_changed {
            messages.push(encode_player_hp(&player));
        }
        if mp_changed {
            messages.push(encode_player_mp(&player));
        }
        messages
    }

    pub(crate) fn auto_pick_attracted_drops(
        &self,
        session: SessionContext,
        actor_id: PlayerId,
        response: &WorldResponse,
    ) -> Vec<Message> {
        let has_attraction = self
            .with_active_player(session.id, |player| {
                player.id == actor_id
                    && player
                        .charms
                        .active_at(ItemTemplateId(219), unix_time_millis())
            })
            .unwrap_or(false);
        if !has_attraction {
            return Vec::new();
        }
        response
            .updates
            .iter()
            .filter_map(|update| match &update.event {
                WorldEvent::MobDamaged {
                    player_id,
                    died: true,
                    drops,
                    ..
                } if *player_id == actor_id => Some(drops),
                WorldEvent::PetMobDamaged {
                    master_id,
                    died: true,
                    drops,
                    ..
                } if *master_id == actor_id => Some(drops),
                _ => None,
            })
            .flatten()
            .filter_map(|item| i16::try_from(item.id).ok())
            .flat_map(|item_id| self.pick_map_item(session, item_id, false))
            .collect()
    }

    pub(crate) fn dispatch_pet_attracted_drops(&self, response: &WorldResponse) {
        let masters = response
            .updates
            .iter()
            .filter_map(|update| match &update.event {
                WorldEvent::PetMobDamaged {
                    master_id,
                    died: true,
                    drops,
                    ..
                } if !drops.is_empty() => Some(*master_id),
                _ => None,
            })
            .collect::<HashSet<_>>();
        for master_id in masters {
            let session_id = self
                .sessions
                .lock()
                .expect("session state poisoned")
                .session_for_player(master_id);
            let Some(session_id) = session_id else {
                continue;
            };
            let session = SessionContext {
                id: session_id,
                peer_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            };
            let messages = self.auto_pick_attracted_drops(session, master_id, response);
            self.send_session_messages(session_id, messages, "pet_drop_auto_pick_send_rejected");
        }
    }

    pub(crate) fn filter_stale_combat_updates(&self, response: &mut WorldResponse) {
        let sessions = self.sessions.lock().expect("session state poisoned");
        let mut highest_hp_versions: HashMap<PlayerId, u64> = HashMap::new();
        let mut highest_mp_versions: HashMap<PlayerId, u64> = HashMap::new();
        let mut highest_pet_versions: HashMap<PlayerId, u64> = HashMap::new();
        let mut rejected_player_deaths = HashSet::new();
        let mut pending_pet_actors: HashMap<PlayerId, super::PetActorState> = HashMap::new();
        let mut pending_pet_hp: HashMap<PlayerId, (u64, i64)> = HashMap::new();
        let mut rejected_pet_updates = HashSet::new();
        for (update_index, update) in response.updates.iter_mut().enumerate() {
            match &update.event {
                WorldEvent::PlayerDied {
                    player_id,
                    zone,
                    combat_version,
                    session_id,
                    ..
                }
                | WorldEvent::PlayerDeathEffectRemoved {
                    player_id,
                    zone,
                    combat_version,
                    session_id,
                    ..
                } => {
                    let accepted = sessions
                        .session_for_player(*player_id)
                        .and_then(|sid| sessions.get(&sid))
                        .is_some_and(|state| {
                            let SessionState::Active(active) = state else {
                                return false;
                            };
                            let current_zone = ZoneKey {
                                map_id: active.player.map_id,
                                zone_id: active.player.zone_id,
                            };
                            if (*session_id != 0 && *session_id < active.session_id)
                                || *zone != current_zone
                            {
                                return false;
                            }
                            if *combat_version == 0 {
                                return active.hp_combat_version == 0
                                    && active.mp_combat_version == 0;
                            }
                            *combat_version > active.hp_combat_version
                                && *combat_version > active.mp_combat_version
                                && highest_hp_versions
                                    .get(player_id)
                                    .is_none_or(|version| combat_version >= version)
                                && highest_mp_versions
                                    .get(player_id)
                                    .is_none_or(|version| combat_version >= version)
                        });
                    if accepted {
                        if *combat_version != 0 {
                            highest_hp_versions.insert(*player_id, *combat_version);
                            highest_mp_versions.insert(*player_id, *combat_version);
                        }
                    } else {
                        update.recipients.clear();
                        rejected_player_deaths.insert((
                            *player_id,
                            *zone,
                            *combat_version,
                            *session_id,
                        ));
                    }
                }
                WorldEvent::PetPointsRecovered {
                    master_id,
                    pet_id,
                    actor,
                    session_id,
                    ..
                }
                | WorldEvent::PetRevived {
                    master_id,
                    pet_id,
                    actor,
                    session_id,
                    ..
                }
                | WorldEvent::PetRevivalChat {
                    master_id,
                    pet_id,
                    actor,
                    session_id,
                    ..
                } if *session_id != actor.session_id
                    || *pet_id != PlayerId(master_id.0.saturating_neg()) =>
                {
                    rejected_pet_updates.insert(update_index);
                }
                WorldEvent::PetStateObserved {
                    master_id,
                    zone,
                    actor,
                    hp,
                    ..
                }
                | WorldEvent::PetPointsRecovered {
                    master_id,
                    zone,
                    actor,
                    hp,
                    ..
                }
                | WorldEvent::PetRevived {
                    master_id,
                    zone,
                    actor,
                    hp,
                    ..
                } => {
                    let accepted = sessions
                        .session_for_player(*master_id)
                        .and_then(|session_id| sessions.get(&session_id))
                        .and_then(|state| {
                            let SessionState::Active(active) = state else {
                                return None;
                            };
                            if !active.owns_pet_event(
                                *master_id,
                                PlayerId(master_id.0.saturating_neg()),
                                *zone,
                                actor,
                            ) {
                                return None;
                            }
                            let mut owned = pending_pet_actors
                                .get(master_id)
                                .or(active.pet_actor.as_ref())?
                                .clone();
                            owned.observe_presence(actor);
                            if actor.sequence <= owned.hp_sequence
                                && actor.sequence <= owned.mp_sequence
                                && actor.sequence <= owned.status_sequence
                            {
                                return None;
                            }
                            if actor.sequence > owned.hp_sequence {
                                pending_pet_hp.insert(*master_id, (actor.sequence, *hp));
                            }
                            owned.hp_sequence = owned.hp_sequence.max(actor.sequence);
                            owned.mp_sequence = owned.mp_sequence.max(actor.sequence);
                            owned.status_sequence = owned.status_sequence.max(actor.sequence);
                            Some(owned)
                        });
                    if let Some(owned) = accepted {
                        pending_pet_actors.insert(*master_id, owned);
                    } else {
                        rejected_pet_updates.insert(update_index);
                    }
                }
                WorldEvent::PetLeft {
                    master_id,
                    pet_id,
                    zone,
                    actor,
                } if sessions
                    .authorizes_terminal_pet_departure(*master_id, *pet_id, *zone, actor) => {}
                WorldEvent::PetLeft {
                    master_id,
                    pet_id,
                    zone,
                    actor,
                } if sessions.authorizes_pet_retirement(*master_id, *pet_id, *zone, actor) => {}
                WorldEvent::PetJoined {
                    master_id,
                    pet_id,
                    zone,
                    actor,
                    ..
                }
                | WorldEvent::PetLeft {
                    master_id,
                    pet_id,
                    zone,
                    actor,
                } => {
                    let accepted = sessions
                        .session_for_player(*master_id)
                        .and_then(|session_id| sessions.get(&session_id))
                        .and_then(|state| {
                            let SessionState::Active(active) = state else {
                                return None;
                            };
                            if !active.owns_pet_event(*master_id, *pet_id, *zone, actor) {
                                return None;
                            }
                            let mut owned = pending_pet_actors
                                .get(master_id)
                                .or(active.pet_actor.as_ref())?
                                .clone();
                            if actor.sequence <= owned.presence_event_sequence
                                || actor.sequence < owned.presence_sequence
                            {
                                return None;
                            }
                            let presence = matches!(update.event, WorldEvent::PetJoined { .. })
                                .then_some(*zone);
                            if actor.presence.sequence != actor.sequence
                                || actor.presence.zone != presence
                            {
                                return None;
                            }
                            owned.observe_presence_event(actor);
                            Some(owned)
                        });
                    if let Some(owned) = accepted {
                        pending_pet_actors.insert(*master_id, owned);
                    } else {
                        rejected_pet_updates.insert(update_index);
                    }
                }
                WorldEvent::PetStatusChanged {
                    master_id,
                    pet_id,
                    zone,
                    actor,
                    ..
                } => {
                    let accepted = sessions
                        .session_for_player(*master_id)
                        .and_then(|session_id| sessions.get(&session_id))
                        .and_then(|state| {
                            let SessionState::Active(active) = state else {
                                return None;
                            };
                            if !active.owns_pet_event(*master_id, *pet_id, *zone, actor) {
                                return None;
                            }
                            let mut owned = pending_pet_actors
                                .get(master_id)
                                .or(active.pet_actor.as_ref())?
                                .clone();
                            if actor.sequence <= owned.status_sequence
                                || actor.presence.sequence < owned.presence_sequence
                            {
                                return None;
                            }
                            owned.observe_presence(actor);
                            owned.status_sequence = actor.sequence;
                            Some(owned)
                        });
                    if let Some(owned) = accepted {
                        pending_pet_actors.insert(*master_id, owned);
                    } else {
                        rejected_pet_updates.insert(update_index);
                    }
                }
                _ => {}
            }
            if let Some(zone) = combat_event_zone(&update.event) {
                update.recipients.retain(|recipient| {
                    sessions
                        .session_for_player(*recipient)
                        .and_then(|sid| sessions.get(&sid))
                        .and_then(|state| match state {
                            SessionState::Active(player) => Some(ZoneKey {
                                map_id: player.map_id,
                                zone_id: player.zone_id,
                            }),
                            SessionState::NeedsCharacter(_) => None,
                        })
                        == Some(zone)
                });
            }

            match &mut update.event {
                WorldEvent::PetJoined {
                    master_id,
                    actor,
                    hp,
                    ..
                } if !rejected_pet_updates.contains(&update_index) => {
                    if let Some(session_id) = sessions.session_for_player(*master_id)
                        && let Some(SessionState::Active(active)) = sessions.get(&session_id)
                        && let Some(current) = active.pet.as_ref()
                    {
                        let latest = pending_pet_hp.get(master_id).copied().unwrap_or((
                            active
                                .pet_actor
                                .as_ref()
                                .map_or(0, |owned| owned.hp_sequence),
                            current.hp,
                        ));
                        if latest.0 > actor.sequence {
                            *hp = latest.1;
                        } else {
                            pending_pet_hp.insert(*master_id, (actor.sequence, *hp));
                            if let Some(owned) = pending_pet_actors.get_mut(master_id) {
                                owned.hp_sequence = actor.sequence;
                            }
                        }
                    }
                }
                WorldEvent::PlayerVitalsChanged {
                    player_id,
                    zone,
                    hp,
                    mp,
                    combat_version,
                    session_id,
                }
                | WorldEvent::PlayerSkillPointsChanged {
                    player_id,
                    zone,
                    hp,
                    mp,
                    combat_version,
                    session_id,
                } => {
                    let Some(sid) = sessions.session_for_player(*player_id) else {
                        update.recipients.clear();
                        *hp = None;
                        *mp = None;
                        continue;
                    };
                    let Some(SessionState::Active(active)) = sessions.get(&sid) else {
                        update.recipients.clear();
                        *hp = None;
                        *mp = None;
                        continue;
                    };
                    let current_zone = ZoneKey {
                        map_id: active.player.map_id,
                        zone_id: active.player.zone_id,
                    };
                    if *session_id != 0 && *session_id < active.session_id {
                        update.recipients.clear();
                        *hp = None;
                        *mp = None;
                        continue;
                    }
                    if *zone != current_zone {
                        update.recipients.clear();
                        *hp = None;
                        *mp = None;
                        continue;
                    }
                    if *combat_version == 0 {
                        if active.hp_combat_version > 0 || active.mp_combat_version > 0 {
                            update.recipients.clear();
                            *hp = None;
                            *mp = None;
                        }
                    } else {
                        let is_hp_stale = *combat_version <= active.hp_combat_version
                            || highest_hp_versions
                                .get(player_id)
                                .is_some_and(|&h| *combat_version < h);
                        if is_hp_stale {
                            *hp = None;
                        } else {
                            highest_hp_versions.insert(*player_id, *combat_version);
                        }

                        let is_mp_stale = *combat_version <= active.mp_combat_version
                            || highest_mp_versions
                                .get(player_id)
                                .is_some_and(|&h| *combat_version < h);
                        if is_mp_stale {
                            *mp = None;
                        } else {
                            highest_mp_versions.insert(*player_id, *combat_version);
                        }

                        if hp.is_none() && mp.is_none() {
                            update.recipients.clear();
                        }
                    }
                }
                WorldEvent::PlayerRevived {
                    player_id,
                    zone,
                    combat_version,
                    ..
                }
                | WorldEvent::SatelliteVitalsRestored {
                    player_id,
                    zone,
                    combat_version,
                    ..
                } => {
                    let Some(sid) = sessions.session_for_player(*player_id) else {
                        update.recipients.clear();
                        continue;
                    };
                    let Some(SessionState::Active(active)) = sessions.get(&sid) else {
                        update.recipients.clear();
                        continue;
                    };
                    let current_zone = ZoneKey {
                        map_id: active.player.map_id,
                        zone_id: active.player.zone_id,
                    };
                    if *zone != current_zone {
                        update.recipients.clear();
                        continue;
                    }
                    if *combat_version != 0 {
                        let is_stale = *combat_version <= active.hp_combat_version
                            || highest_hp_versions
                                .get(player_id)
                                .is_some_and(|&h| *combat_version < h);
                        if is_stale {
                            update.recipients.clear();
                        } else {
                            highest_hp_versions.insert(*player_id, *combat_version);
                            highest_mp_versions.insert(*player_id, *combat_version);
                        }
                    } else if active.hp_combat_version > 0 {
                        update.recipients.clear();
                    }
                }
                WorldEvent::EggMinionAttackedPlayer {
                    pet_master_id: None,
                    combat_version: 0,
                    ..
                } => {}
                WorldEvent::PlayerDamaged {
                    target_id,
                    zone,
                    combat_version,
                    session_id,
                    ..
                }
                | WorldEvent::BossPlayerDamaged {
                    target_id,
                    zone,
                    combat_version,
                    session_id,
                    ..
                }
                | WorldEvent::EggMinionAttackedPlayer {
                    pet_master_id: None,
                    target_id,
                    zone,
                    combat_version,
                    session_id,
                    ..
                } => {
                    if rejected_player_deaths.contains(&(
                        *target_id,
                        *zone,
                        *combat_version,
                        *session_id,
                    )) {
                        update.recipients.clear();
                        continue;
                    }
                    let Some(sid) = sessions.session_for_player(*target_id) else {
                        update.recipients.clear();
                        continue;
                    };
                    let Some(SessionState::Active(active)) = sessions.get(&sid) else {
                        update.recipients.clear();
                        continue;
                    };
                    let current_zone = ZoneKey {
                        map_id: active.player.map_id,
                        zone_id: active.player.zone_id,
                    };
                    if *session_id != 0 && *session_id < active.session_id {
                        update.recipients.clear();
                        continue;
                    }
                    if *zone != current_zone {
                        update.recipients.clear();
                        continue;
                    }
                    if *combat_version == 0 {
                        if active.hp_combat_version > 0 {
                            update.recipients.clear();
                        }
                    } else {
                        let is_stale = *combat_version <= active.hp_combat_version
                            || highest_hp_versions
                                .get(target_id)
                                .is_some_and(|&h| *combat_version < h);
                        if is_stale {
                            update.recipients.clear();
                        } else {
                            highest_hp_versions.insert(*target_id, *combat_version);
                        }
                    }
                }
                WorldEvent::PetPlayerDamaged {
                    target_id,
                    zone,
                    combat_version,
                    session_id,
                    ..
                } => {
                    let target_is_stale = if let Some(sid) = sessions.session_for_player(*target_id)
                    {
                        if let Some(SessionState::Active(active)) = sessions.get(&sid) {
                            let current_zone = ZoneKey {
                                map_id: active.player.map_id,
                                zone_id: active.player.zone_id,
                            };
                            if (*session_id != 0 && *session_id < active.session_id)
                                || *zone != current_zone
                            {
                                true
                            } else if *combat_version == 0 {
                                active.hp_combat_version > 0
                            } else {
                                *combat_version <= active.hp_combat_version
                                    || highest_hp_versions
                                        .get(target_id)
                                        .is_some_and(|&h| *combat_version < h)
                            }
                        } else {
                            true
                        }
                    } else {
                        true
                    };
                    if target_is_stale {
                        update.recipients.clear();
                    } else if *combat_version != 0 {
                        highest_hp_versions.insert(*target_id, *combat_version);
                    }
                }
                WorldEvent::BossPetDamaged {
                    master_id,
                    pet_id,
                    zone,
                    actor,
                    session_id,
                    hp_remaining,
                    ..
                } => {
                    let accepted = sessions
                        .session_for_player(*master_id)
                        .and_then(|sid| sessions.get(&sid))
                        .and_then(|state| {
                            let SessionState::Active(active) = state else {
                                return None;
                            };
                            if !active.owns_pet_event(*master_id, *pet_id, *zone, actor)
                                || *session_id != actor.session_id
                                || actor.presence.sequence == 0
                                || actor.presence.zone != Some(*zone)
                            {
                                return None;
                            }
                            let mut owned = pending_pet_actors
                                .get(master_id)
                                .or(active.pet_actor.as_ref())?
                                .clone();
                            if actor.sequence <= owned.hp_sequence {
                                return None;
                            }
                            owned.hp_sequence = actor.sequence;
                            owned.observe_presence(actor);
                            Some(owned)
                        });
                    if let Some(owned) = accepted {
                        if owned.zone != Some(*zone)
                            || actor.presence.sequence < owned.presence_sequence
                        {
                            update.recipients.clear();
                        }
                        pending_pet_hp.insert(*master_id, (actor.sequence, *hp_remaining));
                        pending_pet_actors.insert(*master_id, owned);
                    } else {
                        update.recipients.clear();
                        rejected_pet_updates.insert(update_index);
                    }
                }
                WorldEvent::PetDamaged {
                    master_id,
                    combat_version,
                    ..
                }
                | WorldEvent::PlayerPetDamaged {
                    master_id,
                    combat_version,
                    ..
                }
                | WorldEvent::EggMinionAttackedPlayer {
                    pet_master_id: Some(master_id),
                    combat_version,
                    ..
                } => {
                    let pet_is_stale = if let Some(sid) = sessions.session_for_player(*master_id) {
                        if let Some(SessionState::Active(active)) = sessions.get(&sid) {
                            if *combat_version != 0 {
                                *combat_version <= active.pet_combat_version
                                    || highest_pet_versions
                                        .get(master_id)
                                        .is_some_and(|&h| *combat_version < h)
                            } else {
                                active.pet_combat_version > 0
                            }
                        } else {
                            true
                        }
                    } else {
                        true
                    };
                    if pet_is_stale {
                        update.recipients.clear();
                    } else if *combat_version != 0 {
                        highest_pet_versions.insert(*master_id, *combat_version);
                    }
                }
                _ => {}
            }
        }
        let mut accepted_joins: HashMap<PlayerId, Vec<&nro_world::PetActorContext>> =
            HashMap::new();
        for (index, update) in response.updates.iter().enumerate() {
            if rejected_pet_updates.contains(&index) {
                continue;
            }
            let WorldEvent::PetJoined {
                master_id, actor, ..
            } = &update.event
            else {
                continue;
            };
            accepted_joins.entry(*master_id).or_default().push(actor);
        }
        for (index, update) in response.updates.iter().enumerate() {
            let WorldEvent::PetLeft {
                master_id,
                pet_id,
                zone,
                actor,
            } = &update.event
            else {
                continue;
            };
            if !sessions.authorizes_pet_retirement(*master_id, *pet_id, *zone, actor) {
                continue;
            }
            let paired = sessions
                .session_for_player(*master_id)
                .and_then(|session_id| sessions.get(&session_id))
                .is_some_and(|state| {
                    let SessionState::Active(active) = state else {
                        return false;
                    };
                    active
                        .pet_actor
                        .as_ref()
                        .and_then(|owned| owned.retirement.as_ref())
                        .is_some_and(|receipt| {
                            accepted_joins.get(master_id).is_some_and(|successors| {
                                successors
                                    .iter()
                                    .any(|successor| receipt.matches_successor(successor))
                            })
                        })
                });
            if !paired {
                rejected_pet_updates.insert(index);
            }
        }
        let mut update_index = 0;
        response.updates.retain(|_| {
            let accepted = !rejected_pet_updates.contains(&update_index);
            update_index += 1;
            accepted
        });
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn apply_world_response(&self, response: &WorldResponse) {
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let mut stats_players = HashSet::new();
        let mut speed_messages = Vec::new();
        for update in &response.updates {
            match &update.event {
                WorldEvent::PlayerDied {
                    player_id,
                    combat_version,
                    session_id,
                    ..
                } => {
                    if update.recipients.contains(player_id) {
                        update_player_vitals(
                            &mut sessions,
                            *player_id,
                            Some(0),
                            Some(0),
                            *combat_version,
                            *session_id,
                        );
                    }
                }
                WorldEvent::PlayerJoined { player_id, .. }
                | WorldEvent::PlayerLeft { player_id, .. } => {
                    super::update_active_session(&mut sessions, *player_id, |active| {
                        active.observe_player_presence(&update.event);
                    });
                }
                WorldEvent::PetStateObserved { master_id, .. }
                | WorldEvent::PetPointsRecovered { master_id, .. }
                | WorldEvent::PetRevived { master_id, .. } => {
                    super::update_active_session(&mut sessions, *master_id, |active| {
                        active.observe_pet_state(&update.event);
                    });
                }
                WorldEvent::PetJoined {
                    master_id,
                    pet_id,
                    zone,
                    actor,
                    hp,
                    ..
                } => {
                    super::update_active_session(&mut sessions, *master_id, |active| {
                        if active.owns_pet_event(*master_id, *pet_id, *zone, actor) {
                            let owned = active.pet_actor.as_mut().expect("owned pet actor exists");
                            if actor.sequence < owned.presence_sequence
                                || actor.presence.zone != Some(*zone)
                            {
                                return;
                            }
                            owned.observe_presence_event(actor);
                            if actor.sequence > owned.hp_sequence {
                                owned.hp_sequence = actor.sequence;
                                let pet = active
                                    .player
                                    .pet
                                    .as_mut()
                                    .expect("owned pet snapshot exists");
                                if pet.hp != *hp {
                                    pet.hp = *hp;
                                    active.dirty_generation =
                                        active.dirty_generation.wrapping_add(1);
                                }
                            }
                        }
                    });
                }
                WorldEvent::PetLeft {
                    master_id,
                    pet_id,
                    zone,
                    actor,
                } => {
                    super::update_active_session(&mut sessions, *master_id, |active| {
                        if active.owns_pet_event(*master_id, *pet_id, *zone, actor) {
                            active
                                .pet_actor
                                .as_mut()
                                .expect("owned pet actor exists")
                                .observe_presence_event(actor);
                        }
                    });
                }
                WorldEvent::WhistleStatsChanged {
                    player_id,
                    percent,
                    duration_ms,
                    ..
                } if update.recipients.contains(player_id) => {
                    let now_ms = unix_time_millis();
                    let deadline = now_ms.saturating_add(*duration_ms);
                    super::update_active_session(&mut sessions, *player_id, |active| {
                        active
                            .player
                            .item_time
                            .set_whistle_hp_bonus(*percent, deadline);
                        active.player.max_hp = active.player.derived_stats_at(now_ms).max_hp;
                        active.dirty_generation = active.dirty_generation.wrapping_add(1);
                    });
                    stats_players.insert(*player_id);
                }
                WorldEvent::PetVitalsChanged {
                    master_id,
                    hp,
                    combat_version,
                    ..
                } if update.recipients.contains(master_id) => {
                    update_pet_hp(&mut sessions, *master_id, *hp, *combat_version);
                }
                WorldEvent::PetRecharged {
                    master_id,
                    hp,
                    mp,
                    combat_version,
                    ..
                } if update.recipients.contains(master_id) => {
                    super::update_active_session(&mut sessions, *master_id, |active| {
                        if *combat_version > active.pet_combat_version {
                            active.pet_combat_version = *combat_version;
                            if let Some(pet) = active.player.pet.as_mut() {
                                pet.hp = *hp;
                                pet.mp = *mp;
                                active.dirty_generation = active.dirty_generation.wrapping_add(1);
                            }
                        }
                    });
                }
                WorldEvent::PetSkillUsed {
                    master_id,
                    skill_template_id,
                    skill_index,
                    pet_mp,
                    used_at_ms,
                    ..
                } if update.recipients.contains(master_id) => {
                    super::update_active_session(&mut sessions, *master_id, |active| {
                        if let Some(pet) = active.player.pet.as_mut() {
                            pet.mp = *pet_mp;
                            if let Some(skill) = pet
                                .skills
                                .get_mut(*skill_index)
                                .filter(|skill| skill.template_id == *skill_template_id)
                            {
                                skill.last_used_at_ms = *used_at_ms;
                            }
                            active.dirty_generation = active.dirty_generation.wrapping_add(1);
                        }
                    });
                }
                WorldEvent::PlayerStaminaChanged { player_id, stamina } => {
                    update_player(&mut sessions, *player_id, |player| {
                        player.stamina = *stamina;
                    });
                }
                WorldEvent::PlayerTeleported {
                    player_id,
                    position,
                    ..
                } => {
                    update_player(&mut sessions, *player_id, |player| {
                        player.position = *position;
                    });
                }
                WorldEvent::SpecialSkillFired {
                    player_id,
                    template_id,
                    ..
                } => {
                    update_player(&mut sessions, *player_id, |player| {
                        if let Some(skill) = player
                            .skills
                            .iter_mut()
                            .find(|skill| skill.template_id == *template_id)
                        {
                            skill.last_used_at_ms = unix_time_millis();
                        }
                    });
                }
                WorldEvent::MonkeyPreparationFinished { player_id, .. }
                    if update.recipients.contains(player_id) =>
                {
                    if let Some(session_id) = sessions.session_for_player(*player_id)
                        && let Some(SessionState::Active(active)) = sessions.get(&session_id)
                    {
                        speed_messages.push((
                            session_id,
                            encode_player_speed(*player_id, active.player.movement_speed()),
                        ));
                    }
                }
                WorldEvent::MonkeyTransformed {
                    player_id,
                    level,
                    duration_ms,
                    monkey_head,
                    ..
                } if update.recipients.contains(player_id) => {
                    let now_ms = unix_time_millis();
                    let deadline = now_ms.saturating_add(*duration_ms);
                    super::update_active_session(&mut sessions, *player_id, |active| {
                        active.monkey_form = Some(*monkey_head);
                        active.player.item_time.set_monkey_bonus(*level, deadline);
                        active.player.max_hp = active.player.derived_stats_at(now_ms).max_hp;
                        active.dirty_generation = active.dirty_generation.wrapping_add(1);
                    });
                    stats_players.insert(*player_id);
                }
                WorldEvent::MonkeyReverted { player_id, .. }
                    if update.recipients.contains(player_id) =>
                {
                    super::update_active_session(&mut sessions, *player_id, |active| {
                        active.monkey_form = None;
                        active.player.item_time.set_monkey_bonus(0, 0);
                        active.player.max_hp =
                            active.player.derived_stats_at(unix_time_millis()).max_hp;
                        active.dirty_generation = active.dirty_generation.wrapping_add(1);
                    });
                    stats_players.insert(*player_id);
                }
                WorldEvent::EggMinionSpawned {
                    owner_id,
                    template_id,
                    hp,
                    ..
                } => {
                    super::update_active_session(&mut sessions, *owner_id, |active| {
                        active.egg_minion = Some((*template_id, *hp));
                    });
                }
                WorldEvent::EggMinionDied { owner_id, .. } => {
                    super::update_active_session(&mut sessions, *owner_id, |active| {
                        active.egg_minion = None;
                    });
                }
                WorldEvent::EggMinionAttackedPlayer {
                    owner_id,
                    target_id,
                    target_hp,
                    combat_version,
                    session_id,
                    pet_master_id,
                    ..
                } => {
                    if let Some(master_id) = pet_master_id {
                        if update.recipients.contains(master_id) {
                            update_pet_hp(&mut sessions, *master_id, *target_hp, *combat_version);
                        }
                    } else if *combat_version != 0 && update.recipients.contains(target_id) {
                        update_player_hp(
                            &mut sessions,
                            *target_id,
                            *target_hp,
                            *combat_version,
                            *session_id,
                        );
                        if *target_hp == 0 && *owner_id != *target_id {
                            let attacker =
                                sessions.session_for_player(*owner_id).and_then(
                                    |sid| match sessions.get(&sid) {
                                        Some(SessionState::Active(active)) => {
                                            Some(active.player.clone())
                                        }
                                        _ => None,
                                    },
                                );
                            if let Some(attacker) = attacker
                                && !attacker.item_time.legacy_effect_active(
                                    LegacyItemTimeEffect::Anonymous,
                                    unix_time_millis(),
                                )
                                && !attacker.item_time.legacy_effect_active(
                                    LegacyItemTimeEffect::SuperAnonymous,
                                    unix_time_millis(),
                                )
                            {
                                update_player(&mut sessions, *target_id, |player| {
                                    let _ = add_enemy(
                                        &self.catalog(),
                                        player,
                                        *owner_id,
                                        Some(&attacker),
                                    );
                                });
                            }
                        }
                    }
                }
                WorldEvent::PlayerVitalsChanged {
                    player_id,
                    hp,
                    mp,
                    combat_version,
                    session_id,
                    ..
                }
                | WorldEvent::PlayerSkillPointsChanged {
                    player_id,
                    hp,
                    mp,
                    combat_version,
                    session_id,
                    ..
                } => {
                    if update.recipients.contains(player_id) {
                        update_player_vitals(
                            &mut sessions,
                            *player_id,
                            *hp,
                            *mp,
                            *combat_version,
                            *session_id,
                        );
                    }
                }
                WorldEvent::MobDamaged { .. } => {}
                WorldEvent::PetMobDamaged {
                    master_id,
                    pet_mp,
                    skill_template_id,
                    skill_index,
                    used_at_ms,
                    ..
                } => {
                    if update.recipients.contains(master_id) {
                        update_player(&mut sessions, *master_id, |player| {
                            if let Some(pet) = player.pet.as_mut() {
                                pet.mp = *pet_mp;
                                if let Some(skill) = pet
                                    .skills
                                    .get_mut(*skill_index)
                                    .filter(|skill| skill.template_id == *skill_template_id)
                                {
                                    skill.last_used_at_ms = *used_at_ms;
                                }
                            }
                        });
                    }
                }
                WorldEvent::PetPlayerDamaged {
                    master_id,
                    target_id,
                    pet_mp,
                    skill_template_id,
                    skill_index,
                    used_at_ms,
                    hp_remaining,
                    combat_version,
                    session_id,
                    died,
                    ..
                } => {
                    if update.recipients.contains(target_id) {
                        if *died {
                            super::update_active_session(&mut sessions, *target_id, |active| {
                                active.monkey_form = None;
                                active.egg_minion = None;
                            });
                        }
                        update_player_hp(
                            &mut sessions,
                            *target_id,
                            *hp_remaining,
                            *combat_version,
                            *session_id,
                        );
                    }
                    update_player(&mut sessions, *master_id, |player| {
                        if let Some(pet) = player.pet.as_mut() {
                            pet.mp = *pet_mp;
                            if let Some(skill) = pet
                                .skills
                                .get_mut(*skill_index)
                                .filter(|skill| skill.template_id == *skill_template_id)
                            {
                                skill.last_used_at_ms = *used_at_ms;
                            }
                        }
                    });
                }
                WorldEvent::PlayerPetDamaged {
                    attacker_id,
                    master_id,
                    hp_remaining,
                    attacker_mp,
                    combat_version,
                    ..
                } => {
                    if update.recipients.contains(master_id) {
                        update_pet_hp(&mut sessions, *master_id, *hp_remaining, *combat_version);
                    }
                    if update.recipients.contains(attacker_id) {
                        update_player_mp(
                            &mut sessions,
                            *attacker_id,
                            *attacker_mp,
                            *combat_version,
                            0,
                        );
                    }
                }
                WorldEvent::BossDamaged { .. } => {}
                WorldEvent::PetBossDamaged {
                    master_id,
                    pet_mp,
                    skill_template_id,
                    skill_index,
                    used_at_ms,
                    ..
                } => {
                    if update.recipients.contains(master_id) {
                        update_player(&mut sessions, *master_id, |player| {
                            if let Some(pet) = player.pet.as_mut() {
                                pet.mp = *pet_mp;
                                if let Some(skill) = pet
                                    .skills
                                    .get_mut(*skill_index)
                                    .filter(|skill| skill.template_id == *skill_template_id)
                                {
                                    skill.last_used_at_ms = *used_at_ms;
                                }
                            }
                        });
                    }
                }
                WorldEvent::BossPlayerDamaged {
                    target_id,
                    hp_remaining,
                    combat_version,
                    session_id,
                    ..
                } => {
                    if update.recipients.contains(target_id) {
                        update_player_hp(
                            &mut sessions,
                            *target_id,
                            *hp_remaining,
                            *combat_version,
                            *session_id,
                        );
                    }
                }
                WorldEvent::PetStatusChanged {
                    master_id,
                    pet_id,
                    zone,
                    actor,
                    status,
                } => super::update_active_session(&mut sessions, *master_id, |active| {
                    if !active.owns_pet_event(*master_id, *pet_id, *zone, actor) {
                        return;
                    }
                    let owned = active.pet_actor.as_mut().expect("owned pet actor exists");
                    if actor.sequence <= owned.status_sequence
                        || actor.presence.sequence < owned.presence_sequence
                    {
                        return;
                    }
                    owned.observe_presence(actor);
                    owned.status_sequence = actor.sequence;
                    active
                        .player
                        .pet
                        .as_mut()
                        .expect("owned pet snapshot exists")
                        .status = i8::from(*status);
                    active.dirty_generation = active.dirty_generation.wrapping_add(1);
                }),
                WorldEvent::PlayerDamaged {
                    attacker_id,
                    target_id,
                    hp_remaining,
                    died,
                    combat_version,
                    session_id,
                    ..
                } => {
                    let attacker = attacker_id.and_then(|attacker_id| {
                        sessions
                            .session_for_player(attacker_id)
                            .and_then(|attacker_session| match sessions.get(&attacker_session) {
                                Some(SessionState::Active(player)) => Some(player.as_ref().clone()),
                                _ => None,
                            })
                    });
                    if update.recipients.contains(target_id) {
                        update_player_hp(
                            &mut sessions,
                            *target_id,
                            *hp_remaining,
                            *combat_version,
                            *session_id,
                        );
                        update_player(&mut sessions, *target_id, |player| {
                            if *died
                                && let (Some(attacker_id), Some(attacker)) =
                                    (attacker_id, attacker.as_ref())
                                && *attacker_id != *target_id
                                && !attacker.item_time.legacy_effect_active(
                                    LegacyItemTimeEffect::Anonymous,
                                    unix_time_millis(),
                                )
                                && !attacker.item_time.legacy_effect_active(
                                    LegacyItemTimeEffect::SuperAnonymous,
                                    unix_time_millis(),
                                )
                            {
                                let _ = add_enemy(
                                    &self.catalog(),
                                    player,
                                    *attacker_id,
                                    Some(attacker),
                                );
                            }
                        });
                    }
                }
                WorldEvent::PetDamaged {
                    master_id,
                    hp_remaining,
                    combat_version,
                    ..
                } => {
                    if update.recipients.contains(master_id) {
                        update_pet_hp(&mut sessions, *master_id, *hp_remaining, *combat_version);
                    }
                }
                WorldEvent::BossPetDamaged {
                    master_id,
                    pet_id,
                    zone,
                    actor,
                    hp_remaining,
                    combat_version,
                    session_id,
                    ..
                } => {
                    super::update_active_session(&mut sessions, *master_id, |active| {
                        if !active.owns_pet_event(*master_id, *pet_id, *zone, actor)
                            || *session_id != actor.session_id
                            || actor.presence.sequence == 0
                            || actor.presence.zone != Some(*zone)
                        {
                            return;
                        }
                        let owned = active.pet_actor.as_mut().expect("owned pet actor exists");
                        if actor.sequence <= owned.hp_sequence {
                            return;
                        }
                        owned.hp_sequence = actor.sequence;
                        owned.observe_presence(actor);
                        active.pet_combat_version = active.pet_combat_version.max(*combat_version);
                        let pet = active
                            .player
                            .pet
                            .as_mut()
                            .expect("owned pet snapshot exists");
                        pet.hp = *hp_remaining;
                        if *hp_remaining == 0 {
                            pet.mp = 0;
                            owned.mp_sequence = owned.mp_sequence.max(actor.sequence);
                        }
                        active.dirty_generation = active.dirty_generation.wrapping_add(1);
                    });
                }
                WorldEvent::PlayerRevived {
                    player_id,
                    hp,
                    mp,
                    combat_version,
                    ..
                } => {
                    if update.recipients.contains(player_id) {
                        update_player_vitals(
                            &mut sessions,
                            *player_id,
                            Some(*hp),
                            Some(*mp),
                            *combat_version,
                            0,
                        );
                    }
                }
                WorldEvent::SatelliteVitalsRestored {
                    player_id,
                    hp,
                    mp,
                    combat_version,
                    ..
                } if update.recipients.contains(player_id) => {
                    update_player_vitals(
                        &mut sessions,
                        *player_id,
                        Some(*hp),
                        Some(*mp),
                        *combat_version,
                        0,
                    );
                }
                _ => {}
            }
        }
        let stats_messages: Vec<_> = stats_players
            .into_iter()
            .filter_map(|player_id| {
                let session_id = sessions.session_for_player(player_id)?;
                match sessions.get(&session_id) {
                    Some(SessionState::Active(active)) => {
                        Some((session_id, encode_player_stats(&active.player)))
                    }
                    _ => None,
                }
            })
            .collect();
        drop(sessions);
        for (session_id, message) in speed_messages {
            self.send_session_messages(session_id, vec![message], "monkey_speed_send_rejected");
        }
        for (session_id, message) in stats_messages {
            self.send_session_messages(session_id, vec![message], "whistle_stats_send_rejected");
        }
    }

    pub(super) fn apply_van_hon_phien_progress(
        &self,
        response: &WorldResponse,
    ) -> Vec<(u64, Vec<Message>)> {
        let mut kills = response
            .updates
            .iter()
            .filter_map(|update| {
                let WorldEvent::PlayerCombatObserved { observation } = &update.event else {
                    return None;
                };
                let (template_id, by_pet) = match observation.event() {
                    WorldEvent::MobDamaged {
                        mob_template_id,
                        died: true,
                        ..
                    } => (*mob_template_id, false),
                    WorldEvent::PetMobDamaged {
                        mob_template_id,
                        died: true,
                        ..
                    } => (*mob_template_id, true),
                    _ => return None,
                };
                nro_world::is_regular_mob_template(template_id).then_some((observation, by_pet))
            })
            .peekable();
        if kills.peek().is_none() {
            return Vec::new();
        }

        #[derive(Default)]
        struct BannerSessionUpdate {
            player_updated: bool,
            pet_updated: bool,
            player_tier: Option<i32>,
            pet_tier: Option<i32>,
        }

        let snapshots = {
            let mut updates = HashMap::<u64, BannerSessionUpdate>::new();
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            for (observation, by_pet) in kills {
                let owner =
                    SessionPlayerOwner::from_authorization(observation.source_authorization());
                if sessions
                    .current_owner_for_session(owner.session_id)
                    .as_ref()
                    != Some(&owner)
                {
                    continue;
                }
                let Some(SessionState::Active(player)) = sessions.get_mut(&owner.session_id) else {
                    continue;
                };
                let Some(actor) = player.player_publication.actor.clone() else {
                    continue;
                };
                let Some(Some(total)) = observation.consume_for_actor(
                    nro_world::PlayerCombatConsumer::VanHonPhien,
                    response,
                    &actor,
                    || Some(record_van_hon_phien_kill(player, by_pet)),
                ) else {
                    continue;
                };
                let entry = updates.entry(owner.session_id).or_default();
                if by_pet {
                    entry.pet_updated = true;
                } else {
                    entry.player_updated = true;
                }
                if total % van_hon_phien::KILLS_PER_TIER == 0 {
                    let tier = Some(total / van_hon_phien::KILLS_PER_TIER);
                    if by_pet {
                        entry.pet_tier = tier;
                    } else {
                        entry.player_tier = tier;
                    }
                }
            }
            updates
                .into_iter()
                .filter_map(|(session_id, update)| {
                    let Some(SessionState::Active(player)) = sessions.get_mut(&session_id) else {
                        return None;
                    };
                    if update.player_tier.is_some() || update.pet_tier.is_some() {
                        player.refresh_derived_vitals_at(unix_time_millis());
                    }
                    Some((session_id, player.as_ref().clone(), update))
                })
                .collect::<Vec<_>>()
        };

        let catalog = self.catalog();
        let max_tier = van_hon_phien::MAX_KILLS / van_hon_phien::KILLS_PER_TIER;
        snapshots
            .into_iter()
            .filter_map(|(session_id, player, update)| {
                let mut messages = Vec::new();
                if update.player_updated {
                    if let Ok(body) = encode_item_body_update(&catalog, &player) {
                        messages.push(body);
                        messages.push(encode_player_appearance(&catalog, &player));
                    }
                }
                if update.player_tier.is_some() || update.pet_tier.is_some() {
                    self.sync_player_equipment_combat(&player);
                    messages.push(encode_player_stats(&player));
                }
                if let Some(tier) = update.player_tier {
                    let text = if tier >= max_tier {
                        let client_version = self.client_version(session_id);
                        messages.push(encode_flag_bag(&catalog, &player, client_version));
                        messages.push(encode_player_aura(&catalog, &player));
                        messages.push(encode_player_appearance(&catalog, &player));
                        self.broadcast_player_flag_bag(&player, client_version);
                        if van_hon_phien::is_vuong_lam_vip_combo(&player) {
                            "Vạn Hồn Phiên đã tích đủ 10.000 linh hồn và hóa thành Nhân Hoàng Cờ!\nKích hoạt hình thái Cải trang Vương Lâm VIP!".to_owned()
                        } else {
                            "Vạn Hồn Phiên đã tích đủ 10.000 linh hồn và hóa thành Nhân Hoàng Cờ!".to_owned()
                        }
                    } else {
                        format!("Vạn Hồn Phiên của bạn đã đạt bậc {tier}.")
                    };
                    messages.extend(Self::notice(&text));
                }
                if update.pet_updated {
                    if let Some(pet) = &player.pet {
                        if let Some(tier) = update.pet_tier {
                            if let Some(world_pet) = self.world_pet(&player) {
                                match self.world.execute(WorldCommand::SyncPet {
                                    master_id: player.id,
                                    sync: world_pet.sync_state(),
                                }) {
                                    Ok(response) => self.apply_world_response(&response),
                                    Err(WorldError::PetNotFound(_)) => {}
                                    Err(error) => logging::event(
                                        Level::Warn,
                                        "world",
                                        "van_hon_phien_pet_sync_failed",
                                        &[
                                            ("player_id", player.id.to_string()),
                                            ("error", error.to_string()),
                                        ],
                                    ),
                                }
                            }
                            let text = if tier >= max_tier {
                                "Vạn Hồn Phiên của đệ tử đã đạt tối đa 10.000 lính (Bậc 10/10)!"
                                    .to_owned()
                            } else {
                                format!("Vạn Hồn Phiên của đệ tử đã đạt bậc {tier}.")
                            };
                            messages.extend(Self::notice(&text));
                        }
                        if let Ok(detail) =
                            encode_pet_detail(&catalog, pet, self.client_version(session_id))
                        {
                            messages.push(detail);
                        }
                    }
                }
                (!messages.is_empty()).then_some((session_id, messages))
            })
            .collect()
    }

    pub(crate) fn apply_kill_mob_task(
        &self,
        session: SessionContext,
        actor_id: PlayerId,
        response: &WorldResponse,
    ) -> Vec<Message> {
        let mut killed_mobs = response
            .updates
            .iter()
            .filter_map(|update| match &update.event {
                WorldEvent::MobDamaged {
                    player_id,
                    mob_template_id,
                    died: true,
                    ..
                } if *player_id == actor_id => Some(*mob_template_id),
                _ => None,
            })
            .peekable();
        if killed_mobs.peek().is_none() {
            return Vec::new();
        }
        let catalog = self.catalog();
        let now_ms = unix_time_millis();
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            return Vec::new();
        };
        if player.id != actor_id {
            return Vec::new();
        }
        let mut messages = Vec::new();
        for mob_template_id in killed_mobs {
            if player.item_time.daily_task.record(
                super::daily_tasks::day_at(now_ms),
                Some(mob_template_id),
                1,
            ) {
                messages.extend(Self::notice(
                    "Đã xong nhiệm vụ hàng ngày. Hãy gặp Bò Mộng để nhận thưởng.",
                ));
            }
            match advance_kill_mob_task(&catalog, player, mob_template_id, now_ms) {
                Ok(TaskProgressUpdate::NoChange) => {}
                Ok(TaskProgressUpdate::CountUpdated) => {
                    messages.push(self.task_count_message(player));
                }
                Ok(TaskProgressUpdate::NextSubTask) => messages.push(encode_next_sub_task()),
                Ok(TaskProgressUpdate::NextMainTask) => match encode_main_task(&catalog, player) {
                    Ok(message) => messages.push(message),
                    Err(error) => messages.extend(Self::protocol_failure(
                        session,
                        "main_task_progress",
                        &error,
                    )),
                },
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "task",
                        "kill_mob_progress_rejected",
                        &[
                            ("player_id", actor_id.to_string()),
                            ("mob_template_id", mob_template_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                }
            }
        }
        messages
    }

    pub(crate) fn apply_kill_player_task(
        &self,
        session: SessionContext,
        actor_id: PlayerId,
        response: &WorldResponse,
    ) -> Vec<Message> {
        let killed_player = response.updates.iter().any(|update| {
            matches!(
                &update.event,
                WorldEvent::PlayerDamaged {
                    attacker_id: Some(attacker_id),
                    died: true,
                    ..
                } if *attacker_id == actor_id
            ) || matches!(
                &update.event,
                WorldEvent::PlayerPetDamaged {
                    attacker_id,
                    died: true,
                    ..
                } if *attacker_id == actor_id
            ) || matches!(
                &update.event,
                WorldEvent::EggMinionAttackedPlayer {
                    owner_id,
                    target_hp: 0,
                    combat_version,
                    ..
                } if *owner_id == actor_id && *combat_version != 0
            )
        });
        if !killed_player {
            return Vec::new();
        }

        let (player, update) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            if player.id != actor_id {
                return Vec::new();
            }
            let update = match advance_kill_player_task(&self.catalog(), player, unix_time_millis())
            {
                Ok(update) => update,
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "task",
                        "kill_player_progress_rejected",
                        &[
                            ("player_id", actor_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                    return Vec::new();
                }
            };
            (player.as_ref().clone(), update)
        };
        self.task_progress_messages(session, &player, update, "kill_player_task_progress")
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn apply_boss_kill_reward(
        &self,
        response: &WorldResponse,
    ) -> Vec<(u64, Vec<Message>)> {
        let mut results = Vec::new();
        for update in &response.updates {
            let WorldEvent::PlayerCombatObserved { observation } = &update.event else {
                continue;
            };
            let (boss_id, boss_name, phase_index) = match observation.event() {
                WorldEvent::BossDamaged {
                    boss_id,
                    boss_name,
                    phase_index,
                    died: true,
                    ..
                }
                | WorldEvent::PetBossDamaged {
                    boss_id,
                    boss_name,
                    phase_index,
                    died: true,
                    ..
                }
                | WorldEvent::EggMinionKilledBoss {
                    boss_id,
                    boss_name,
                    phase_index,
                    ..
                } => (*boss_id, boss_name, *phase_index),
                _ => continue,
            };
            let Ok(current_level) = i8::try_from(phase_index) else {
                continue;
            };
            if super::martial_arts::is_arena_boss(boss_id) {
                continue;
            }
            let owner = SessionPlayerOwner::from_authorization(observation.source_authorization());
            let canonical_boss_id = observation.boss_canonical_id().unwrap_or(boss_id);
            let noel_final=super::noel::score_boss(canonical_boss_id) && self.noel.active(unix_time_millis())
                && LegacyBossCatalog::from_catalog(&self.catalog()).manifests().iter()
                   .find(|m|m.legacy_id==canonical_boss_id).is_none_or(|m|phase_index+1==m.phases.len());
            let mut noel_msg=String::new();
            let hunt_reward = canonical_boss_id != -236
                && !crate::world_bosses::is_karin_or_training_boss(canonical_boss_id);
            let rewarded = {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                if sessions
                    .current_owner_for_session(owner.session_id)
                    .as_ref()
                    != Some(&owner)
                {
                    continue;
                }
                let Some(SessionState::Active(stored)) = sessions.get_mut(&owner.session_id) else {
                    continue;
                };
                let Some(actor) = stored.player_publication.actor.clone() else {
                    continue;
                };
                observation.consume_for_actor(
                    nro_world::PlayerCombatConsumer::BossReward,
                    response,
                    &actor,
                    || {
                        let mut candidate = stored.as_ref().clone();
                        let previous_task = (candidate.main_task.id, candidate.main_task.index);
                        let task_update = match advance_kill_boss_task(
                            &self.catalog(),
                            &mut candidate,
                            canonical_boss_id,
                            current_level,
                            unix_time_millis(),
                        ) {
                            Ok(update) => update,
                            Err(error) => {
                                logging::event(
                                    Level::Warn,
                                    "boss",
                                    "reward_rejected",
                                    &[
                                        ("player_id", owner.player_id.to_string()),
                                        ("boss_id", canonical_boss_id.to_string()),
                                        ("error", error.to_string()),
                                    ],
                                );
                                return None;
                            }
                        };
                        if hunt_reward {
                            candidate.event_points.add_boss_hunt(1);
                            let now=unix_time_millis();
                            if noel_final && self.noel.active(now){
                                noel_msg=super::noel::boss_bonus(&self.catalog(),&mut candidate,canonical_boss_id,now,self.next_drop_entropy());
                            }
                        }
                        **stored = candidate.clone();
                        Some((candidate, task_update, previous_task))
                    },
                )
            };
            let Some((player, task_update, previous_task)) = rewarded else {
                continue;
            };
            let mut messages = match task_update {
                TaskProgressUpdate::NoChange => Vec::new(),
                TaskProgressUpdate::CountUpdated => vec![self.task_count_message(&player)],
                TaskProgressUpdate::NextSubTask => vec![encode_next_sub_task()],
                TaskProgressUpdate::NextMainTask => {
                    match encode_main_task(&self.catalog(), &player) {
                        Ok(message) => vec![message],
                        Err(error) => {
                            logging::event(
                                Level::Warn,
                                "task",
                                "kill_boss_progress_encode_failed",
                                &[
                                    ("player_id", owner.player_id.to_string()),
                                    ("boss_id", canonical_boss_id.to_string()),
                                    ("error", error.to_string()),
                                ],
                            );
                            Vec::new()
                        }
                    }
                }
            };
            if task_update != TaskProgressUpdate::NoChange {
                let quest_notice = match previous_task {
                    (9, 1) => Some(
                        "Tàu Pảy Pảy quá mạnh! Hãy mau bỏ chạy bay lên Tháp Karin gặp Thần Mèo!",
                    ),
                    (10, 0) => Some(
                        "Chúc mừng con đã đánh thắng Thần Mèo! Giờ hãy xuống Rừng Karin tiêu diệt Tàu Pảy Pảy!",
                    ),
                    (10, 1) => Some(
                        "Bạn đã tiêu diệt Tàu Pảy Pảy! Hãy nói chuyện với Bò Mộng tại Rừng Karin.",
                    ),
                    _ => None,
                };
                if let Some(notice) = quest_notice {
                    messages.extend(Self::notice(notice));
                }
            }
            messages.extend(self.on_practice_boss_killed(
                owner.session_id,
                canonical_boss_id,
                previous_task,
            ));
            if !noel_msg.is_empty(){
                messages.extend(nro_services::encode_item_bag_update(&self.catalog(),&player));
                messages.extend(Self::notice(&noel_msg));
            }
            if hunt_reward && let Some(message) = boss_hunt_reward_notice(boss_name) {
                messages.push(message);
            }
            if !messages.is_empty() {
                results.push((owner.session_id, messages));
            }
        }
        results
    }

    pub(crate) fn ensure_karin_quest_boss_spawned(
        &self,
        player: &PlayerSnapshot,
        canonical_id: i32,
    ) -> bool {
        let (expected_map, spawn_pos) = match canonical_id {
            crate::world_bosses::TAU_PAY_PAY_BOSS_ID => (
                nro_domain::MapId(47),
                Position { x: 460, y: 336 },
            ),
            crate::world_bosses::THAN_MEO_KARIN_BOSS_ID => (
                nro_domain::MapId(46),
                Position { x: 350, y: 408 },
            ),
            _ => return false,
        };
        if player.map_id != expected_map {
            return false;
        }
        let zone_index = usize::try_from(player.zone_id.0.max(0)).unwrap_or(0);
        let runtime_id = crate::world_bosses::runtime_boss_instance_id(canonical_id, zone_index);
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
                return true;
            }
        }

        let catalog = self.catalog();
        let mut definition = match crate::world_bosses::duplicate_legacy_boss_definition(
            &catalog,
            canonical_id,
            runtime_id,
        ) {
            Ok(definition) => definition,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "boss",
                    "karin_quest_boss_definition_failed",
                    &[
                        ("canonical_id", canonical_id.to_string()),
                        ("error", error),
                    ],
                );
                return false;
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
                "karin_quest_boss_register_failed",
                &[
                    ("boss_id", runtime_id.to_string()),
                    ("error", error.to_string()),
                ],
            );
            return false;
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
                true
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "boss",
                    "karin_quest_boss_spawn_failed",
                    &[
                        ("boss_id", runtime_id.to_string()),
                        ("map_id", expected_map.0.to_string()),
                        ("zone_id", player.zone_id.0.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                false
            }
        }
    }

    pub(crate) fn apply_tau_pay_pay_encounter_progress(
        &self,
        response: &WorldResponse,
    ) -> Vec<(u64, Vec<Message>)> {
        let mut candidate_players = Vec::new();
        for update in &response.updates {
            let (boss_id, player_id) = match update.event {
                WorldEvent::BossDamaged {
                    boss_id,
                    player_id,
                    ..
                } => (boss_id, player_id),
                WorldEvent::PetBossDamaged {
                    boss_id,
                    master_id,
                    ..
                } => (boss_id, master_id),
                WorldEvent::BossPlayerDamaged {
                    boss_id,
                    target_id,
                    ..
                } => (boss_id, target_id),
                _ => continue,
            };
            let canonical_id = self.canonical_instance_boss_id(boss_id);
            if matches!(
                canonical_id,
                crate::world_bosses::TAU_PAY_PAY_BOSS_ID | -89
            ) && !candidate_players.contains(&player_id)
            {
                candidate_players.push(player_id);
            }
        }
        if candidate_players.is_empty() {
            return Vec::new();
        }

        let catalog = self.catalog();
        let now_ms = unix_time_millis();
        let mut results = Vec::new();
        for player_id in candidate_players {
            let progressed = {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                let Some(session_id) = sessions.session_for_player(player_id) else {
                    continue;
                };
                let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) else {
                    continue;
                };
                if (active.main_task.id, active.main_task.index) != (9, 1) {
                    continue;
                }
                match advance_encounter_tau_pay_pay_task(&catalog, active, now_ms) {
                    Ok(update) if update != TaskProgressUpdate::NoChange => {
                        Some((session_id, active.as_ref().clone(), update))
                    }
                    _ => None,
                }
            };
            let Some((session_id, player, update)) = progressed else {
                continue;
            };
            let session = SessionContext {
                id: session_id,
                peer_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            };
            let mut messages = self.task_progress_messages(
                session,
                &player,
                update,
                "tau_pay_pay_encounter_progress",
            );
            messages.extend(Self::notice(
                "Tàu Pảy Pảy quá mạnh! Hãy mau bỏ chạy bay lên Tháp Karin gặp Thần Mèo!",
            ));
            if !messages.is_empty() {
                results.push((session_id, messages));
            }
        }
        results
    }

    pub(crate) fn apply_mob_progression_gain(
        &self,
        session: SessionContext,
        actor_id: PlayerId,
        response: &WorldResponse,
    ) -> Vec<Message> {
        let observations = response
            .updates
            .iter()
            .filter_map(|update| {
                let WorldEvent::PlayerCombatObserved { observation } = &update.event else {
                    return None;
                };
                matches!(observation.event(), WorldEvent::MobDamaged { player_id, damage, .. }
                if *player_id == actor_id && *damage > 0)
                .then_some(observation)
            })
            .collect::<Vec<_>>();
        if observations.is_empty() {
            return Vec::new();
        }
        let (_, flag) = self.world_pk_state(actor_id);
        let vip_active = self.session_vip_active(session.id);
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if sessions
            .current_owner_for_session(session.id)
            .is_none_or(|owner| owner.player_id != actor_id)
        {
            return Vec::new();
        }
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            return Vec::new();
        };
        let Some(actor) = player.player_publication.actor.clone() else {
            return Vec::new();
        };
        let mut messages = Vec::new();
        for observation in observations {
            if let Some(batch) = observation.consume_for_actor(
                nro_world::PlayerCombatConsumer::MobProgression,
                response,
                &actor,
                || {
                    Some(self.apply_mob_progression_hit(
                        session,
                        player,
                        observation.event(),
                        flag,
                        vip_active,
                    ))
                },
            ) {
                messages.extend(batch);
            }
        }
        messages
    }

    pub(super) fn apply_mob_progression_hit(
        &self,
        session: SessionContext,
        player: &mut super::ActivePlayerSession,
        event: &WorldEvent,
        flag: i8,
        vip_active: bool,
    ) -> Vec<Message> {
        let WorldEvent::MobDamaged {
            player_id,
            zone,
            mob_template_id,
            mob_level,
            mob_max_hp,
            mob_max_potential,
            damage,
            satellite_intelligent,
            ..
        } = event
        else {
            return Vec::new();
        };
        if *player_id != player.id || *damage <= 0 {
            return Vec::new();
        }
        let catalog = self.catalog();
        let Some(map) = catalog.maps.get(&zone.map_id) else {
            return Vec::new();
        };
        let now_ms = unix_time_millis();
        let source = MobProgressionSource {
            map_id: zone.map_id,
            map_type: map.map_type,
            mob_level: *mob_level,
            mob_max_hp: *mob_max_hp,
            mob_max_potential: *mob_max_potential,
            damage: *damage,
            modifiers: MobProgressionModifiers::default()
                .with_flag(flag)
                .with_vip(vip_active)
                .with_demon_tail(player.item_time.demon_tail_active(now_ms))
                .with_mask(player.item_time.mask_active(now_ms))
                .with_holy_water_multiplier(player.item_time.holy_water_multiplier(now_ms))
                .with_satellite_intelligent(*satellite_intelligent)
                .with_intrinsic_bonus_percent(player.intrinsic.progression_bonus_percent())
                .with_server_rate(self.live_mob_server_rate(zone.map_id, *mob_template_id)),
        };
        let mut messages = Vec::new();
        match apply_mob_progression_service(&catalog, player, source, now_ms) {
            Ok(Some(outcome)) => {
                match outcome.task_update {
                    TaskProgressUpdate::NoChange => {}
                    TaskProgressUpdate::CountUpdated => {
                        messages.push(self.task_count_message(player))
                    }
                    TaskProgressUpdate::NextSubTask => messages.push(encode_next_sub_task()),
                    TaskProgressUpdate::NextMainTask => match encode_main_task(&catalog, player) {
                        Ok(message) => messages.push(message),
                        Err(error) => messages.extend(Self::protocol_failure(
                            session,
                            "power_task_progress",
                            &error,
                        )),
                    },
                }
                messages.push(encode_power_potential_gain(outcome.amount));
            }
            Ok(None) => {}
            Err(error) => logging::event(
                Level::Warn,
                "progression",
                "mob_progression_rejected",
                &[
                    ("player_id", player.id.to_string()),
                    ("mob_level", mob_level.to_string()),
                    ("error", error.to_string()),
                ],
            ),
        }
        messages
    }

    pub(crate) fn apply_pet_mob_progression_gain(
        &self,
        response: &WorldResponse,
    ) -> Vec<(u64, Vec<Message>)> {
        let events: Vec<_> =
            response
                .updates
                .iter()
                .filter_map(|update| match &update.event {
                    WorldEvent::PetMobDamaged {
                        master_id,
                        zone,
                        mob_template_id,
                        mob_level,
                        mob_max_hp,
                        mob_max_potential,
                        damage,
                        ..
                    } if *damage > 0 => {
                        let map_type = self.catalog().maps.get(&zone.map_id)?.map_type;
                        let (_, flag) = self.world_pk_state(*master_id);
                        Some((
                            *master_id,
                            MobProgressionSource {
                                map_id: zone.map_id,
                                map_type,
                                mob_level: *mob_level,
                                mob_max_hp: *mob_max_hp,
                                mob_max_potential: *mob_max_potential,
                                damage: *damage,
                                modifiers: MobProgressionModifiers::default()
                                    .with_flag(flag)
                                    .with_server_rate(self.live_disciple_mob_server_rate(
                                        zone.map_id,
                                        *mob_template_id,
                                    )),
                            },
                        ))
                    }
                    _ => None,
                })
                .collect();
        let mut batches = Vec::new();
        for (master_id, mut source) in events {
            let now_ms = unix_time_millis();
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(session_id) = sessions.session_for_player(master_id) else {
                continue;
            };
            let Some(SessionState::Active(player)) = sessions.get_mut(&session_id) else {
                continue;
            };
            source.modifiers = source
                .modifiers
                .with_vip(self.session_vip_active(session_id))
                .with_pet_double(player.item_time.disciple_double_active(now_ms));
            let outcome =
                match apply_pet_mob_progression_service(&self.catalog(), player, source, now_ms) {
                    Ok(outcome) => outcome,
                    Err(error) => {
                        logging::event(
                            Level::Warn,
                            "progression",
                            "pet_mob_progression_rejected",
                            &[
                                ("player_id", master_id.to_string()),
                                ("mob_level", source.mob_level.to_string()),
                                ("error", error.to_string()),
                            ],
                        );
                        continue;
                    }
                };
            let Some(outcome) = outcome else {
                continue;
            };
            let snapshot = player.as_ref().clone();
            let mut messages = match outcome.task_update {
                TaskProgressUpdate::NoChange => Vec::new(),
                TaskProgressUpdate::CountUpdated => vec![self.task_count_message(&snapshot)],
                TaskProgressUpdate::NextSubTask => vec![encode_next_sub_task()],
                TaskProgressUpdate::NextMainTask => {
                    match encode_main_task(&self.catalog(), &snapshot) {
                        Ok(message) => vec![message],
                        Err(error) => {
                            logging::event(
                                Level::Warn,
                                "task",
                                "pet_power_task_progress_failed",
                                &[
                                    ("player_id", master_id.to_string()),
                                    ("error", error.to_string()),
                                ],
                            );
                            Vec::new()
                        }
                    }
                }
            };
            if outcome.master_amount > 0 {
                messages.push(encode_power_potential_gain(outcome.master_amount));
            }
            if !messages.is_empty() {
                batches.push((session_id, messages));
            }
        }
        batches
    }

    fn intrinsic_cooldown_message(
        &self,
        owner: &SessionPlayerOwner,
        action: &PlayerCombatAction,
    ) -> Option<Message> {
        let committed = action.committed_skill_use()?;
        if *owner != SessionPlayerOwner::from_authorization(action.source_authorization()) {
            return None;
        }
        let sessions = self.sessions.lock().expect("session state poisoned");
        if sessions
            .current_owner_for_session(owner.session_id)
            .as_ref()
            != Some(owner)
        {
            return None;
        }
        let Some(SessionState::Active(player)) = sessions.get(&owner.session_id) else {
            return None;
        };
        let intrinsic = player.intrinsic.technique_bonuses().intrinsic;
        if intrinsic.cooldown_reduction_percent(committed.template_id) == 0 {
            return None;
        }
        let skill = self.active_skill(player, committed.template_id)?;
        let cooldown = skill.spec.effective_cooldown_ms(
            &player.activation_set_bonuses(),
            player.intrinsic.technique.core,
            intrinsic,
        );
        action.publish_if_current(|| encode_skill_cooldown(skill.spec.skill_id, cooldown))
    }

    pub(super) fn egg_cooldown_at_login(
        &self,
        player: &PlayerSnapshot,
        now_ms: u64,
    ) -> Option<Message> {
        let mut skill = self.active_skill(player, SkillTemplateId(12))?;
        skill.spec.cooldown_ms = skill.spec.effective_cooldown_ms(
            &player.activation_set_bonuses(),
            player.intrinsic.technique.core,
            player.intrinsic.technique_bonuses().intrinsic,
        );
        let remaining = skill.cooldown_remaining_ms(now_ms);
        (remaining > 0).then(|| encode_skill_cooldown(skill.spec.skill_id, remaining))
    }

    pub(crate) fn apply_committed_skill_clock(
        &self,
        owner: &SessionPlayerOwner,
        action: &PlayerCombatAction,
        learned_before: &[nro_domain::LearnedSkill],
    ) {
        if *owner != SessionPlayerOwner::from_authorization(action.source_authorization()) {
            return;
        }
        let Some(committed) = action
            .committed_skill_use()
            .filter(|committed| committed.learned_clock_updated)
        else {
            return;
        };
        let Some(before) = learned_before
            .iter()
            .find(|skill| skill.template_id == committed.template_id)
        else {
            return;
        };
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if sessions
            .current_owner_for_session(owner.session_id)
            .as_ref()
            != Some(owner)
        {
            return;
        }
        let _ = action.publish_if_current(|| {
            let Some(SessionState::Active(player)) = sessions.get_mut(&owner.session_id) else {
                return;
            };
            if let Some(skill) = player.skills.iter_mut().find(|skill| **skill == *before) {
                skill.last_used_at_ms = unix_time_millis().saturating_sub(1);
            }
        });
    }
}

fn encode_skill_cooldown(skill_id: i16, remaining_ms: u64) -> Message {
    let mut writer = nro_protocol::MessageWriter::new();
    writer.write_i16(skill_id);
    writer.write_i32(i32::try_from(remaining_ms).unwrap_or(i32::MAX));
    writer.into_message(-94)
}

#[cfg(test)]
mod mob_farm_cap_tests {
    use super::*;
    use nro_services::mob_farm::{CHILL_COIN_TEMPLATE_ID, MAX_CHILL_COINS_PER_MOB};

    #[test]
    fn mob_farm_coin_cap_is_shared_by_default_and_custom_drops() {
        let mut remaining = MAX_CHILL_COINS_PER_MOB;
        assert_eq!(
            mob_farm_drop_quantity(CHILL_COIN_TEMPLATE_ID, 10, &mut remaining),
            Some(10)
        );
        assert_eq!(
            mob_farm_drop_quantity(CHILL_COIN_TEMPLATE_ID, 10, &mut remaining),
            Some(5)
        );
        assert_eq!(
            mob_farm_drop_quantity(CHILL_COIN_TEMPLATE_ID, 1, &mut remaining),
            None
        );
        assert_eq!(remaining, 0);
        assert_eq!(
            mob_farm_drop_quantity(ItemTemplateId(76), 500_000, &mut remaining),
            Some(500_000)
        );
    }

    #[test]
    fn mob_farm_coin_cap_rejects_negative_and_limits_oversized_rewards() {
        let mut remaining = MAX_CHILL_COINS_PER_MOB;
        assert_eq!(
            mob_farm_drop_quantity(CHILL_COIN_TEMPLATE_ID, -1, &mut remaining),
            None
        );
        assert_eq!(remaining, MAX_CHILL_COINS_PER_MOB);
        assert_eq!(
            mob_farm_drop_quantity(CHILL_COIN_TEMPLATE_ID, i32::MAX, &mut remaining),
            Some(15)
        );
        assert_eq!(remaining, 0);
    }
}
