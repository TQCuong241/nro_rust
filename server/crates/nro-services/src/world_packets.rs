use crate::{
    ServiceError,
    chat_packets::encode_zone_chat,
    player_packets::{
        encode_combat_flag_entity, encode_combat_flag_icon, encode_item_time, encode_player_exit,
        encode_player_move,
    },
};
use nro_domain::PlayerId;
use nro_protocol::{Message, MessageWriter};
use nro_world::{MapItem, WorldCompanion, WorldEvent, WorldPet, WorldResponse, WorldUpdate};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TargetedMessage {
    pub recipients: Vec<nro_domain::PlayerId>,
    pub message: Message,
}

pub fn encode_world_response(response: &WorldResponse) -> Result<Vec<Message>, ServiceError> {
    Ok(encode_targeted_world_response(response)?
        .into_iter()
        .map(|targeted| targeted.message)
        .collect())
}

pub fn encode_targeted_world_response(
    response: &WorldResponse,
) -> Result<Vec<TargetedMessage>, ServiceError> {
    let mut messages = Vec::new();
    for update in &response.updates {
        messages.extend(encode_targeted_world_update(update)?);
    }
    Ok(messages)
}

pub fn encode_targeted_world_update(
    update: &WorldUpdate,
) -> Result<Vec<TargetedMessage>, ServiceError> {
    if let Some(messages) = encode_monkey_update(update)? {
        return Ok(messages);
    }
    let mut messages = Vec::new();
    if let Some(message) = encode_standalone_update(update)? {
        messages.push(message);
        return Ok(messages);
    }
    messages.extend(encode_targeted_update(update)?);
    let owner_hp = match &update.event {
        WorldEvent::PlayerDamaged {
            target_id,
            hp_remaining,
            ..
        }
        | WorldEvent::PetPlayerDamaged {
            target_id,
            hp_remaining,
            ..
        }
        | WorldEvent::BossPlayerDamaged {
            target_id,
            hp_remaining,
            ..
        } => Some((*target_id, *hp_remaining)),
        _ => None,
    };
    if let Some((player_id, hp)) = owner_hp
        && update.recipients.contains(&player_id)
    {
        let mut writer = MessageWriter::new();
        writer.write_u8(5);
        writer.write_stat_i64(hp.max(0));
        messages.push(TargetedMessage {
            recipients: vec![player_id],
            message: writer.into_message(-30),
        });
    }
    Ok(messages)
}

fn encode_targeted_update(update: &WorldUpdate) -> Result<Vec<TargetedMessage>, ServiceError> {
    if matches!(
        update.event,
        WorldEvent::BossDamaged { .. }
            | WorldEvent::PetBossDamaged { .. }
            | WorldEvent::BossPlayerDamaged { .. }
    ) {
        return encode_boss_combat_update(update);
    }
    if matches!(update.event, WorldEvent::PlayerDamaged { .. }) {
        return encode_player_damage_update(update);
    }
    if matches!(update.event, WorldEvent::PetPlayerDamaged { .. }) {
        return encode_pet_player_damage_update(update);
    }
    if matches!(update.event, WorldEvent::PlayerPetDamaged { .. }) {
        return encode_player_pet_damage_update(update);
    }
    if matches!(update.event, WorldEvent::PetDamaged { .. }) {
        return encode_pet_damage_update(update);
    }
    if let Some(messages) = encode_simple_targeted_update(update) {
        return Ok(messages);
    }
    let mut messages = Vec::new();
    match &update.event {
        WorldEvent::EffectApplied {
            caster_id,
            player_id,
            effect_id: 33,
            duration_ms,
            ..
        } => {
            let mut writer = MessageWriter::new();
            writer.write_u8(1);
            writer.write_u8(0);
            writer.write_u8(33);
            writer.write_i32(player_wire_id(player_id.0)?);
            writer.write_i32(player_wire_id(caster_id.0)?);
            messages.push(targeted(update, writer.into_message(-124)));
            if *duration_ms >= 1_000 && update.recipients.contains(player_id) {
                messages.push(TargetedMessage {
                    recipients: vec![*player_id],
                    message: encode_item_time(3784, *duration_ms),
                });
            }
        }
        WorldEvent::EffectRemoved {
            player_id,
            effect_id: 33,
            ..
        } => {
            let mut writer = MessageWriter::new();
            writer.write_u8(0);
            writer.write_u8(0);
            writer.write_u8(33);
            writer.write_i32(player_wire_id(player_id.0)?);
            messages.push(targeted(update, writer.into_message(-124)));
        }
        WorldEvent::PlayerItemTimerChanged {
            player_id,
            icon_id: 3784,
            duration_ms,
            ..
        } if update.recipients.contains(player_id) => {
            messages.push(TargetedMessage {
                recipients: vec![*player_id],
                message: encode_item_time(3784, *duration_ms),
            });
        }
        WorldEvent::SkillCharging {
            player_id,
            skill_id,
            template_id: nro_domain::SkillTemplateId(11),
            duration_ms,
            ..
        } => {
            let mut writer = MessageWriter::new();
            writer.write_u8(4);
            writer.write_i32(player_wire_id(player_id.0)?);
            writer.write_i16(*skill_id);
            writer.write_i16(*duration_ms as i16);
            messages.push(targeted(update, writer.into_message(-45)));
        }
        WorldEvent::SpecialSkillCharged {
            player_id,
            template_id,
            dir,
            time_gong_ms,
            type_item,
            ..
        } => {
            let pose_type: u8 = match template_id.0 {
                24 => 1,
                25 => 2,
                26 => 3,
                _ => 1,
            };
            let wire_dir: i8 = if *dir < 0 { -1 } else { 1 };
            let type_paint: i8 = if *type_item == 2 { 2 } else { 1 };
            let mut writer = MessageWriter::new();
            writer.write_u8(20);
            writer.write_i32(player_wire_id(player_id.0)?);
            writer.write_i16(template_id.0);
            writer.write_u8(pose_type);
            writer.write_i8(wire_dir);
            writer.write_i16(i16::try_from(*time_gong_ms).unwrap_or(2_000));
            writer.write_u8(0);
            writer.write_i8(type_paint);
            writer.write_i8(*type_item as i8);
            messages.push(targeted(update, writer.into_message(-45)));
        }
        WorldEvent::SpecialSkillFired {
            player_id,
            template_id,
            x,
            y,
            duration_ms,
            range,
            type_item,
            targets,
            ..
        } => {
            let type_paint: i8 = if *type_item == 2 { 2 } else { 1 };
            let mut writer = MessageWriter::new();
            writer.write_u8(21);
            writer.write_i32(player_wire_id(player_id.0)?);
            writer.write_i16(template_id.0);
            writer.write_i16(*x);
            writer.write_i16(*y);
            writer.write_i16(i16::try_from(*duration_ms).unwrap_or(3_000));
            writer.write_i16((*range).max(0));
            writer.write_i8(type_paint);
            let capped_targets = targets.len().min(127);
            writer.write_u8(capped_targets as u8);
            for target in targets.iter().take(capped_targets) {
                match *target {
                    nro_world::WorldSkillTarget::Mob(mob_index) => {
                        writer.write_u8(0);
                        writer.write_u8(u8::try_from(mob_index).unwrap_or_default());
                    }
                    nro_world::WorldSkillTarget::Player(pid) => {
                        writer.write_u8(1);
                        writer.write_i32(player_wire_id(pid.0)?);
                    }
                    nro_world::WorldSkillTarget::Pet(master_id) => {
                        writer.write_u8(1);
                        writer.write_i32(-player_wire_id(master_id.0)?);
                    }
                    nro_world::WorldSkillTarget::Boss(boss_id) => {
                        writer.write_u8(1);
                        writer.write_i32(boss_id);
                    }
                }
            }
            writer.write_i8(*type_item as i8);
            messages.push(targeted(update, writer.into_message(-45)));
        }
        WorldEvent::PetMobDamaged {
            pet_id,
            skill_id,
            mob_index,
            damage,
            hp_remaining,
            critical,
            died,
            drops,
            ..
        } => messages.extend(encode_mob_damage(
            update,
            &MobDamageData {
                actor_id: *pet_id,
                skill_id: *skill_id,
                mob_index: *mob_index,
                damage: *damage,
                hp_remaining: *hp_remaining,
                critical: *critical,
                died: *died,
                drops,
            },
        )?),
        WorldEvent::MobDamaged {
            player_id,
            skill_id,
            mob_index,
            damage,
            hp_remaining,
            critical,
            died,
            drops,
            ..
        } => messages.extend(encode_mob_damage(
            update,
            &MobDamageData {
                actor_id: *player_id,
                skill_id: *skill_id,
                mob_index: *mob_index,
                damage: *damage,
                hp_remaining: *hp_remaining,
                critical: *critical,
                died: *died,
                drops,
            },
        )?),
        WorldEvent::PlayerFlagChanged {
            player_id,
            pet_id,
            flag,
            ..
        } => messages.extend(encode_flag_change(update, *player_id, *pet_id, *flag)?),
        _ => {}
    }
    Ok(messages)
}

fn encode_simple_targeted_update(update: &WorldUpdate) -> Option<Vec<TargetedMessage>> {
    match &update.event {
        WorldEvent::MobRespawned {
            mob_index,
            template_id,
            elite_level,
            hp,
            ..
        } => Some(vec![
            encode_mob_respawn(update, *mob_index, template_id.0, *elite_level, *hp),
            encode_mob_max_hp(update, *mob_index, *hp),
        ]),
        WorldEvent::SatelliteVitalsRestored {
            hp,
            mp,
            hp_recovered,
            mp_recovered,
            ..
        } => Some(encode_satellite_vitals(
            update,
            *hp,
            *mp,
            *hp_recovered,
            *mp_recovered,
        )),
        _ => None,
    }
}

fn encode_satellite_vitals(
    update: &WorldUpdate,
    hp: i64,
    mp: i64,
    hp_recovered: i64,
    mp_recovered: i64,
) -> Vec<TargetedMessage> {
    let mut messages = Vec::new();
    for (subcommand, value, recovered) in [(5_u8, hp, hp_recovered), (6, mp, mp_recovered)] {
        if recovered <= 0 {
            continue;
        }
        let mut writer = MessageWriter::new();
        writer.write_u8(subcommand);
        writer.write_stat_i64(value);
        messages.push(targeted(update, writer.into_message(-30)));
    }
    messages
}

fn encode_mob_respawn(
    update: &WorldUpdate,
    mob_index: i16,
    template_id: i16,
    elite_level: i8,
    hp: i64,
) -> TargetedMessage {
    let mut writer = MessageWriter::new();
    writer.write_i8(java_byte(mob_index));
    writer.write_i8(java_byte(template_id));
    writer.write_i8(elite_level);
    writer.write_stat_i64(hp);
    targeted(update, writer.into_message(-13))
}

fn encode_mob_max_hp(update: &WorldUpdate, mob_index: i16, hp: i64) -> TargetedMessage {
    let mut writer = MessageWriter::new();
    writer.write_i8(java_byte(mob_index));
    writer.write_stat_i64(hp);
    targeted(update, writer.into_message(87))
}

fn encode_flag_change(
    update: &WorldUpdate,
    player_id: nro_domain::PlayerId,
    pet_id: Option<nro_domain::PlayerId>,
    flag: i8,
) -> Result<Vec<TargetedMessage>, ServiceError> {
    let mut messages = vec![targeted(update, encode_combat_flag_entity(player_id, flag))];
    if flag > 0 {
        messages.push(targeted(update, encode_combat_flag_icon(flag)?));
    }
    if let Some(pet_id) = pet_id {
        messages.push(targeted(update, encode_combat_flag_entity(pet_id, flag)));
        if flag > 0 {
            messages.push(targeted(update, encode_combat_flag_icon(flag)?));
        }
    }
    Ok(messages)
}

fn encode_boss_combat_update(update: &WorldUpdate) -> Result<Vec<TargetedMessage>, ServiceError> {
    let (actor_id, skill_id, target_id, damage, critical, died) = match &update.event {
        WorldEvent::BossDamaged {
            player_id,
            boss_id,
            skill_id,
            damage,
            critical,
            died,
            ..
        } => (
            player_wire_id(player_id.0)?,
            *skill_id,
            *boss_id,
            *damage,
            *critical,
            *died,
        ),
        WorldEvent::PetBossDamaged {
            pet_id,
            boss_id,
            skill_id,
            damage,
            critical,
            died,
            ..
        } => (
            player_wire_id(pet_id.0)?,
            *skill_id,
            *boss_id,
            *damage,
            *critical,
            *died,
        ),
        WorldEvent::BossPlayerDamaged {
            boss_id,
            skill_id,
            target_id,
            damage,
            critical,
            died,
            ..
        } => (
            *boss_id,
            *skill_id,
            player_wire_id(target_id.0)?,
            *damage,
            *critical,
            *died,
        ),
        _ => return Ok(Vec::new()),
    };
    let mut writer = MessageWriter::new();
    writer.write_i32(actor_id);
    writer.write_i8(java_byte(skill_id));
    writer.write_u8(1);
    writer.write_i32(target_id);
    writer.write_u8(1);
    writer.write_u8(0);
    writer.write_stat_i64(damage);
    writer.write_bool(died);
    writer.write_bool(critical);
    Ok(vec![targeted(update, writer.into_message(-60))])
}

fn encode_player_damage_update(update: &WorldUpdate) -> Result<Vec<TargetedMessage>, ServiceError> {
    match &update.event {
        WorldEvent::PlayerDamaged {
            attacker_id: Some(attacker_id),
            skill_id: Some(skill_id),
            target_id,
            damage,
            critical,
            died,
            ..
        } => {
            let mut writer = MessageWriter::new();
            writer.write_i32(player_wire_id(attacker_id.0)?);
            writer.write_i8(java_byte(*skill_id));
            writer.write_i8(1);
            writer.write_i32(player_wire_id(target_id.0)?);
            writer.write_i8(1);
            writer.write_i8(0);
            writer.write_stat_i64(*damage);
            writer.write_bool(*died);
            writer.write_bool(*critical);
            Ok(vec![targeted(update, writer.into_message(-60))])
        }
        WorldEvent::PlayerDamaged {
            attacker_id: None,
            source_mob_index,
            target_id,
            hp_remaining,
            damage,
            ..
        } => encode_mob_player_damage(
            update,
            source_mob_index.unwrap_or(-1),
            *target_id,
            *damage,
            *hp_remaining,
        ),
        _ => Ok(Vec::new()),
    }
}

fn encode_pet_damage_update(update: &WorldUpdate) -> Result<Vec<TargetedMessage>, ServiceError> {
    let WorldEvent::PetDamaged {
        pet_id,
        source_mob_index,
        hp_remaining,
        ..
    } = &update.event
    else {
        return Ok(Vec::new());
    };
    let mut writer = MessageWriter::new();
    writer.write_i8(java_byte(*source_mob_index));
    writer.write_i32(player_wire_id(pet_id.0)?);
    writer.write_stat_i64(*hp_remaining);
    Ok(vec![targeted(update, writer.into_message(-10))])
}

fn encode_pet_player_damage_update(
    update: &WorldUpdate,
) -> Result<Vec<TargetedMessage>, ServiceError> {
    let WorldEvent::PetPlayerDamaged {
        pet_id,
        skill_id,
        target_id,
        damage,
        critical,
        died,
        ..
    } = &update.event
    else {
        return Ok(Vec::new());
    };
    let mut writer = MessageWriter::new();
    writer.write_i32(player_wire_id(pet_id.0)?);
    writer.write_i8(java_byte(*skill_id));
    writer.write_u8(1);
    writer.write_i32(player_wire_id(target_id.0)?);
    writer.write_u8(1);
    writer.write_u8(0);
    writer.write_stat_i64(*damage);
    writer.write_bool(*died);
    writer.write_bool(*critical);
    Ok(vec![targeted(update, writer.into_message(-60))])
}

fn encode_player_pet_damage_update(
    update: &WorldUpdate,
) -> Result<Vec<TargetedMessage>, ServiceError> {
    let WorldEvent::PlayerPetDamaged {
        attacker_id,
        pet_id,
        skill_id,
        damage,
        critical,
        died,
        ..
    } = &update.event
    else {
        return Ok(Vec::new());
    };
    let mut writer = MessageWriter::new();
    writer.write_i32(player_wire_id(attacker_id.0)?);
    writer.write_i8(java_byte(*skill_id));
    writer.write_u8(1);
    writer.write_i32(player_wire_id(pet_id.0)?);
    writer.write_u8(1);
    writer.write_u8(0);
    writer.write_stat_i64(*damage);
    writer.write_bool(*died);
    writer.write_bool(*critical);
    Ok(vec![targeted(update, writer.into_message(-60))])
}

#[derive(Clone, Copy)]
struct MobDamageData<'a> {
    actor_id: nro_domain::PlayerId,
    skill_id: i16,
    mob_index: i16,
    damage: i64,
    hp_remaining: i64,
    critical: bool,
    died: bool,
    drops: &'a [MapItem],
}

fn encode_mob_damage(
    update: &WorldUpdate,
    data: &MobDamageData<'_>,
) -> Result<Vec<TargetedMessage>, ServiceError> {
    let mut messages = Vec::with_capacity(2);
    let mut attack = MessageWriter::new();
    attack.write_i32(player_wire_id(data.actor_id.0)?);
    attack.write_i8(java_byte(data.skill_id));
    attack.write_i8(java_byte(data.mob_index));
    messages.push(targeted(update, attack.into_message(54)));

    let mut result = MessageWriter::new();
    result.write_i8(java_byte(data.mob_index));
    if data.died {
        result.write_stat_i64(data.damage);
        result.write_bool(data.critical);
        result.write_i8(java_byte(
            i16::try_from(data.drops.len()).unwrap_or(i16::MAX),
        ));
        for item in data.drops {
            write_mob_drop(&mut result, item);
        }
        messages.push(targeted(update, result.into_message(-12)));
    } else {
        result.write_stat_i64(data.hp_remaining);
        result.write_stat_i64(data.damage);
        result.write_bool(data.critical);
        result.write_i32(-1);
        messages.push(targeted(update, result.into_message(-9)));
    }
    Ok(messages)
}

fn encode_mob_player_damage(
    update: &WorldUpdate,
    mob_index: i16,
    target_id: nro_domain::PlayerId,
    damage: i64,
    hp_remaining: i64,
) -> Result<Vec<TargetedMessage>, ServiceError> {
    let mut direct = MessageWriter::new();
    direct.write_i8(java_byte(mob_index));
    direct.write_stat_i64(damage);
    let mut messages = Vec::new();
    if update.recipients.contains(&target_id) {
        messages.push(TargetedMessage {
            recipients: vec![target_id],
            message: direct.into_message(-11),
        });
    }

    let observers: Vec<_> = update
        .recipients
        .iter()
        .copied()
        .filter(|recipient| *recipient != target_id)
        .collect();
    if !observers.is_empty() {
        let mut observed = MessageWriter::new();
        observed.write_i8(java_byte(mob_index));
        observed.write_i32(player_wire_id(target_id.0)?);
        observed.write_stat_i64(hp_remaining);
        messages.push(TargetedMessage {
            recipients: observers,
            message: observed.into_message(-10),
        });
    }
    Ok(messages)
}

fn encode_map_item_drop(item: &MapItem) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(java_i16(item.id));
    writer.write_i16(item.template_id.0);
    writer.write_i16(item.position.x);
    writer.write_i16(item.position.y);
    writer.write_i32(3);
    writer.into_message(68)
}

fn write_mob_drop(writer: &mut MessageWriter, item: &MapItem) {
    writer.write_i16(java_i16(item.id));
    writer.write_i16(item.template_id.0);
    writer.write_i16(item.position.x);
    writer.write_i16(item.position.y);
    writer.write_i32(item.owner.map_or(-1, |owner| java_i32(owner.0)));
}

fn encode_standalone_update(update: &WorldUpdate) -> Result<Option<TargetedMessage>, ServiceError> {
    if let Some(message) = encode_egg_minion_update(update)? {
        return Ok(Some(message));
    }
    if let Some(message) = encode_boss_standalone_update(update)? {
        return Ok(Some(message));
    }
    if let Some(message) = encode_pet_standalone_update(update)? {
        return Ok(Some(message));
    }
    match &update.event {
        WorldEvent::SkillActivated {
            player_id,
            skill_id,
            ..
        } => Ok(Some(targeted(
            update,
            encode_skill_effect(*player_id, *skill_id, 8)?,
        ))),
        WorldEvent::PlayerHpObserved {
            player_id,
            hp,
            max_hp,
            ..
        }
        | WorldEvent::PetPointsRecovered {
            pet_id: player_id,
            hp,
            max_hp,
            ..
        } => {
            let mut writer = MessageWriter::new();
            writer.write_u8(14);
            writer.write_i32(player_wire_id(player_id.0)?);
            writer.write_stat_i64(*hp);
            writer.write_u8(0);
            writer.write_stat_i64(*max_hp);
            Ok(Some(TargetedMessage {
                recipients: update
                    .recipients
                    .iter()
                    .copied()
                    .filter(|id| id != player_id)
                    .collect(),
                message: writer.into_message(-30),
            }))
        }
        WorldEvent::PlayerLeft { player_id, .. } => {
            Ok(Some(targeted(update, encode_player_exit(*player_id))))
        }
        WorldEvent::PlayerMoved {
            player_id,
            position,
            ..
        } => Ok(Some(TargetedMessage {
            recipients: update
                .recipients
                .iter()
                .copied()
                .filter(|recipient| recipient != player_id)
                .collect(),
            message: encode_player_move(*player_id, *position),
        })),
        WorldEvent::PlayerStaminaChanged { stamina, .. } => {
            let mut writer = MessageWriter::new();
            writer.write_i16(*stamina);
            Ok(Some(targeted(update, writer.into_message(-68))))
        }
        WorldEvent::PlayerRevived {
            player_id,
            hp,
            mp,
            position,
            ..
        } => {
            let mut writer = MessageWriter::new();
            writer.write_i8(15);
            writer.write_i32(player_wire_id(player_id.0)?);
            writer.write_stat_i64(*hp);
            writer.write_stat_i64(*mp);
            writer.write_i16(position.x);
            writer.write_i16(position.y);
            Ok(Some(targeted(update, writer.into_message(-30))))
        }
        WorldEvent::PlayerPkChanged {
            player_id, pk_type, ..
        } => {
            let mut writer = MessageWriter::new();
            writer.write_u8(35);
            writer.write_i32(player_wire_id(player_id.0)?);
            writer.write_i8(*pk_type);
            Ok(Some(targeted(update, writer.into_message(-30))))
        }
        WorldEvent::ZoneMobSummary { .. } => Ok(None),
        WorldEvent::MapItemDropped { item, .. } => {
            Ok(Some(targeted(update, encode_map_item_drop(item))))
        }
        WorldEvent::MapItemPicked {
            player_id, item, ..
        } => {
            let mut writer = MessageWriter::new();
            writer.write_i16(java_i16(item.id));
            writer.write_i32(player_wire_id(player_id.0)?);
            Ok(Some(TargetedMessage {
                recipients: update
                    .recipients
                    .iter()
                    .copied()
                    .filter(|recipient| recipient != player_id)
                    .collect(),
                message: writer.into_message(-19),
            }))
        }
        WorldEvent::MapItemDisappeared { item_id, .. } => {
            let mut writer = MessageWriter::new();
            writer.write_i16(java_i16(*item_id));
            Ok(Some(targeted(update, writer.into_message(-21))))
        }
        _ => Ok(None),
    }
}

fn encode_monkey_update(
    update: &WorldUpdate,
) -> Result<Option<Vec<TargetedMessage>>, ServiceError> {
    let mut messages = Vec::new();
    match &update.event {
        WorldEvent::MonkeyPreparing {
            player_id,
            skill_id,
            ..
        }
        | WorldEvent::MonkeyCastStarted {
            player_id,
            skill_id,
            ..
        } => {
            messages.push(targeted(
                update,
                encode_skill_effect(*player_id, *skill_id, 6)?,
            ));
            if matches!(&update.event, WorldEvent::MonkeyPreparing { .. })
                && update.recipients.contains(player_id)
            {
                messages.push(TargetedMessage {
                    recipients: vec![*player_id],
                    message: crate::player_packets::encode_player_speed(*player_id, 0),
                });
            }
        }
        WorldEvent::MonkeyTransformed {
            player_id,
            skill_id,
            head,
            body,
            leg,
            ..
        } => {
            messages.push(targeted(
                update,
                encode_skill_effect(*player_id, *skill_id, 6)?,
            ));
            messages.push(targeted(
                update,
                encode_transformation_appearance(*player_id, [*head, *body, *leg], true)?,
            ));
        }
        WorldEvent::MonkeyAppearanceObserved {
            player_id,
            head,
            body,
            leg,
            ..
        } => {
            messages.push(targeted(
                update,
                encode_transformation_appearance(*player_id, [*head, *body, *leg], true)?,
            ));
        }
        WorldEvent::MonkeyReverted {
            player_id,
            selected_skill_id,
            monkey_skill_id,
            head,
            body,
            leg,
            ..
        } => {
            if let Some(skill_id) = selected_skill_id {
                messages.push(targeted(
                    update,
                    encode_skill_effect(*player_id, *skill_id, 5)?,
                ));
            }
            if let Some(skill_id) = monkey_skill_id {
                messages.push(targeted(
                    update,
                    encode_skill_effect(*player_id, *skill_id, 6)?,
                ));
            }
            let mut writer = MessageWriter::new();
            writer.write_i8(-1);
            writer.write_i32(player_wire_id(player_id.0)?);
            messages.push(targeted(update, writer.into_message(-90)));
            messages.push(targeted(
                update,
                encode_transformation_appearance(*player_id, [*head, *body, *leg], false)?,
            ));
        }
        _ => return Ok(None),
    }
    Ok(Some(messages))
}

fn encode_skill_effect(
    player_id: PlayerId,
    skill_id: i16,
    effect: u8,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(effect);
    writer.write_i32(player_wire_id(player_id.0)?);
    writer.write_i16(skill_id);
    Ok(writer.into_message(-45))
}

fn encode_transformation_appearance(
    player_id: PlayerId,
    parts: [i16; 3],
    monkey: bool,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_i32(player_wire_id(player_id.0)?);
    for part in parts {
        writer.write_i16(part);
    }
    writer.write_u8(u8::from(monkey));
    Ok(writer.into_message(-90))
}

fn encode_egg_minion_update(update: &WorldUpdate) -> Result<Option<TargetedMessage>, ServiceError> {
    let mut writer = MessageWriter::new();
    match &update.event {
        WorldEvent::EggMinionSpawned {
            owner_id,
            template_id,
            hp,
            ..
        } => {
            writer.write_u8(0);
            writer.write_i32(player_wire_id(owner_id.0)?);
            writer.write_i16(*template_id);
            writer.write_stat_i64(*hp);
        }
        WorldEvent::EggMinionDied { owner_id, .. } => {
            writer.write_u8(6);
            writer.write_i32(player_wire_id(owner_id.0)?);
        }
        WorldEvent::EggMinionLeft { owner_id, .. } => {
            writer.write_u8(7);
            writer.write_i32(player_wire_id(owner_id.0)?);
        }
        WorldEvent::EggMinionAttackedMob {
            owner_id,
            mob_index,
            mob_hp,
            damage,
            ..
        } => {
            writer.write_u8(3);
            writer.write_i32(player_wire_id(owner_id.0)?);
            writer.write_i32(i32::from(*mob_index));
            writer.write_stat_i64(*mob_hp);
            writer.write_stat_i64(*damage);
        }
        WorldEvent::EggMinionAttackedPlayer {
            owner_id,
            target_id,
            damage,
            target_hp,
            ..
        } => {
            writer.write_u8(2);
            writer.write_i32(player_wire_id(owner_id.0)?);
            writer.write_i32(player_wire_id(target_id.0)?);
            writer.write_stat_i64(*damage);
            writer.write_stat_i64(*target_hp);
        }
        _ => return Ok(None),
    }
    Ok(Some(targeted(update, writer.into_message(-95))))
}

fn encode_boss_standalone_update(
    update: &WorldUpdate,
) -> Result<Option<TargetedMessage>, ServiceError> {
    match &update.event {
        WorldEvent::BossVitalsChanged {
            boss_id,
            hp,
            max_hp,
            ..
        }
        | WorldEvent::BossVitalsRefreshed {
            boss_id,
            hp,
            max_hp,
            ..
        } => {
            let mut writer = MessageWriter::new();
            writer.write_u8(14);
            writer.write_i32(*boss_id);
            writer.write_stat_i64(*hp);
            writer.write_u8(0);
            writer.write_stat_i64(*max_hp);
            Ok(Some(targeted(update, writer.into_message(-30))))
        }
        WorldEvent::BossJoined {
            boss_id,
            position,
            name,
            gender,
            head,
            body,
            leg,
            flag_bag,
            aura,
            effect_front,
            pk_type,
            flag,
            hp,
            max_hp,
            ..
        } => Ok(Some(targeted(
            update,
            encode_boss_presence_fields(&BossPresenceData {
                boss_id: *boss_id,
                position: *position,
                name,
                gender: *gender,
                head: *head,
                body: *body,
                leg: *leg,
                flag_bag: *flag_bag,
                aura: *aura,
                effect_front: *effect_front,
                pk_type: *pk_type,
                flag: *flag,
                hp: *hp,
                max_hp: *max_hp,
            })?,
        ))),
        WorldEvent::BossLeft { boss_id, .. } => Ok(Some(targeted(
            update,
            encode_player_exit(nro_domain::PlayerId(i64::from(*boss_id))),
        ))),
        WorldEvent::BossMoved {
            boss_id, position, ..
        } => Ok(Some(targeted(
            update,
            encode_player_move(nro_domain::PlayerId(i64::from(*boss_id)), *position),
        ))),
        WorldEvent::BossChat { boss_id, text, .. } => Ok(Some(targeted(
            update,
            encode_zone_chat(nro_domain::PlayerId(i64::from(*boss_id)), text)?,
        ))),
        WorldEvent::BossDamageReflected {
            boss_id,
            damage,
            hp_remaining,
            ..
        } => {
            let mut result = MessageWriter::new();
            result.write_i32(*boss_id);
            result.write_stat_i64(*hp_remaining);
            result.write_stat_i64(*damage);
            result.write_bool(false);
            result.write_i32(-1);
            Ok(Some(targeted(update, result.into_message(56))))
        }
        WorldEvent::MobDamageReflected {
            mob_index,
            damage,
            hp_remaining,
            ..
        } => {
            let mut result = MessageWriter::new();
            result.write_i8(java_byte(*mob_index));
            result.write_stat_i64(*hp_remaining);
            result.write_stat_i64(*damage);
            result.write_bool(false);
            result.write_i32(-1);
            Ok(Some(targeted(update, result.into_message(-9))))
        }
        _ => Ok(None),
    }
}

#[derive(Clone, Copy)]
struct BossPresenceData<'a> {
    boss_id: i32,
    position: nro_domain::Position,
    name: &'a str,
    gender: i8,
    head: i16,
    body: i16,
    leg: i16,
    flag_bag: i16,
    aura: i16,
    effect_front: i8,
    pk_type: i8,
    flag: i8,
    hp: i64,
    max_hp: i64,
}

fn encode_boss_presence_fields(data: &BossPresenceData<'_>) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_i32(data.boss_id);
    writer.write_i32(if matches!(data.boss_id, -214 | -348) {
        -100
    } else {
        -1
    });
    writer.write_u8(0);
    writer.write_bool(false);
    writer.write_i8(data.pk_type);
    writer.write_i8(data.gender);
    writer.write_i8(data.gender);
    writer.write_i16(data.head);
    writer.write_utf(data.name)?;
    writer.write_stat_i64(data.hp);
    writer.write_stat_i64(data.max_hp);
    writer.write_i16(data.body);
    writer.write_i16(data.leg);
    writer.write_i8(java_byte(data.flag_bag));
    writer.write_i8(-1);
    writer.write_i16(data.position.x);
    writer.write_i16(data.position.y);
    writer.write_i16(0);
    writer.write_i16(0);
    writer.write_u8(0);
    writer.write_i8(-1);
    writer.write_u8(0);
    writer.write_i16(-1);
    writer.write_i8(data.flag);
    writer.write_u8(0);
    writer.write_i16(data.aura);
    writer.write_i8(data.effect_front);
    writer.write_i16(-1);
    Ok(writer.into_message(-5))
}

#[allow(clippy::too_many_lines)]
fn encode_pet_standalone_update(
    update: &WorldUpdate,
) -> Result<Option<TargetedMessage>, ServiceError> {
    match &update.event {
        WorldEvent::PetRevived {
            pet_id,
            hp,
            max_hp,
            position,
            ..
        } => {
            let mut writer = MessageWriter::new();
            writer.write_u8(15);
            writer.write_i32(player_wire_id(pet_id.0)?);
            writer.write_stat_i64(*hp);
            writer.write_stat_i64(*max_hp);
            writer.write_i16(position.x);
            writer.write_i16(position.y);
            Ok(Some(targeted(update, writer.into_message(-30))))
        }
        WorldEvent::PetJoined {
            pet_id,
            position,
            name,
            gender,
            head,
            body,
            leg,
            level,
            hp,
            max_hp,
            pk_type,
            flag,
            aura,
            flag_bag,
            mount_id,
            ..
        } => Ok(Some(targeted(
            update,
            encode_pet_presence_fields(&PetPresenceData {
                pet_id: *pet_id,
                position: *position,
                name,
                gender: *gender,
                head: *head,
                body: *body,
                leg: *leg,
                level: *level,
                hp: *hp,
                max_hp: *max_hp,
                pk_type: *pk_type,
                flag: *flag,
                aura: *aura,
                flag_bag: *flag_bag,
                mount_id: *mount_id,
            })?,
        ))),
        WorldEvent::PetLeft { pet_id, .. } => {
            Ok(Some(targeted(update, encode_player_exit(*pet_id))))
        }
        WorldEvent::PetMoved {
            pet_id, position, ..
        } => Ok(Some(targeted(
            update,
            encode_player_move(*pet_id, *position),
        ))),
        WorldEvent::PetHomePatrolChat { pet_id, .. } => Ok(Some(targeted(
            update,
            encode_zone_chat(
                *pet_id,
                "L\u{00e0} do b\u{1ea1}n kh\u{00f4}ng ch\u{01a1}i \u{0111}\u{1ed3} \u{0111}\u{1ea5}y b\u{1ea1}n \u{1ea1}!",
            )?,
        ))),
        WorldEvent::PetChat { pet_id, text, .. } => {
            Ok(Some(targeted(update, encode_zone_chat(*pet_id, text)?)))
        }
        WorldEvent::PetAppearanceChanged {
            pet_id,
            head,
            body,
            leg,
            ..
        } => Ok(Some(targeted(
            update,
            encode_pet_appearance(*pet_id, *head, *body, *leg),
        ))),
        WorldEvent::CompanionJoined {
            companion_id,
            position,
            name,
            gender,
            head,
            body,
            leg,
            level,
            hp,
            max_hp,
            pk_type,
            flag,
            ..
        } => Ok(Some(targeted(
            update,
            encode_pet_presence_fields(&PetPresenceData {
                pet_id: *companion_id,
                position: *position,
                name,
                gender: *gender,
                head: *head,
                body: *body,
                leg: *leg,
                level: *level,
                hp: *hp,
                max_hp: *max_hp,
                pk_type: *pk_type,
                flag: *flag,
                aura: -1,
                flag_bag: -1,
                mount_id: -1,
            })?,
        ))),
        WorldEvent::CompanionLeft { companion_id, .. } => {
            Ok(Some(targeted(update, encode_player_exit(*companion_id))))
        }
        WorldEvent::CompanionMoved {
            companion_id,
            position,
            ..
        } => Ok(Some(targeted(
            update,
            encode_player_move(*companion_id, *position),
        ))),
        WorldEvent::CompanionAppearanceChanged {
            companion_id,
            head,
            body,
            leg,
            ..
        } => Ok(Some(targeted(
            update,
            encode_pet_appearance(*companion_id, *head, *body, *leg),
        ))),
        _ => Ok(None),
    }
}

pub fn encode_pet_presence_messages(pet: &WorldPet) -> Result<Vec<Message>, ServiceError> {
    Ok(vec![encode_pet_presence(pet)?])
}

pub fn encode_pet_presence(pet: &WorldPet) -> Result<Message, ServiceError> {
    encode_pet_presence_fields(&PetPresenceData {
        pet_id: pet.id,
        position: pet.position,
        name: &pet.name,
        gender: pet.gender,
        head: pet.head,
        body: pet.body,
        leg: pet.leg,
        level: pet.level,
        hp: pet.combat.hp,
        max_hp: pet.combat.max_hp,
        pk_type: pet.targeting.pk_type,
        flag: pet.targeting.flag,
        aura: pet.aura,
        flag_bag: pet.equipment_effects.flag_bag.unwrap_or(-1),
        mount_id: pet.equipment_effects.mount_id.unwrap_or(-1),
    })
}

pub fn encode_companion_presence(companion: &WorldCompanion) -> Result<Message, ServiceError> {
    encode_pet_presence_fields(&PetPresenceData {
        pet_id: companion.id,
        position: companion.position,
        name: &companion.name,
        gender: companion.gender,
        head: companion.head,
        body: companion.body,
        leg: companion.leg,
        level: companion.level,
        hp: companion.hp,
        max_hp: companion.max_hp,
        pk_type: companion.pk_type,
        flag: companion.flag,
        aura: -1,
        flag_bag: -1,
        mount_id: -1,
    })
}

#[derive(Clone, Copy)]
struct PetPresenceData<'a> {
    pet_id: nro_domain::PlayerId,
    position: nro_domain::Position,
    name: &'a str,
    gender: i8,
    head: i16,
    body: i16,
    leg: i16,
    level: u8,
    hp: i64,
    max_hp: i64,
    pk_type: i8,
    flag: i8,
    aura: i16,
    flag_bag: i16,
    mount_id: i16,
}

fn encode_pet_presence_fields(data: &PetPresenceData<'_>) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_i32(player_wire_id(data.pet_id.0)?);
    writer.write_i32(-1);
    writer.write_u8(data.level);
    writer.write_bool(false);
    writer.write_i8(data.pk_type);
    writer.write_i8(data.gender);
    writer.write_i8(data.gender);
    writer.write_i16(data.head);
    writer.write_utf(data.name)?;
    writer.write_stat_i64(data.hp);
    writer.write_stat_i64(data.max_hp);
    writer.write_i16(data.body);
    writer.write_i16(data.leg);
    writer.write_u8(data.flag_bag as u8);
    writer.write_i8(-1);
    writer.write_i16(data.position.x);
    writer.write_i16(data.position.y);
    writer.write_i16(0);
    writer.write_i16(0);
    writer.write_u8(0);
    writer.write_i8(0);
    writer.write_u8(0);
    writer.write_i16(data.mount_id);
    writer.write_i8(data.flag);
    writer.write_u8(0);
    writer.write_i16(data.aura);
    writer.write_i8(-1);
    writer.write_i16(-1);
    Ok(writer.into_message(-5))
}

#[must_use]
pub fn encode_pet_appearance(
    pet_id: nro_domain::PlayerId,
    head: i16,
    body: i16,
    leg: i16,
) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_i32(java_i32(pet_id.0));
    writer.write_i16(head);
    writer.write_i16(body);
    writer.write_i16(leg);
    writer.write_u8(0);
    writer.into_message(-90)
}

fn targeted(update: &WorldUpdate, message: Message) -> TargetedMessage {
    TargetedMessage {
        recipients: update.recipients.clone(),
        message,
    }
}

fn player_wire_id(value: i64) -> Result<i32, ServiceError> {
    i32::try_from(value).map_err(|_| ServiceError::InvalidState("player id exceeds Java int"))
}

fn java_i32(value: i64) -> i32 {
    let bytes = value.to_be_bytes();
    i32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])
}

fn java_i16(value: i32) -> i16 {
    let bytes = value.to_be_bytes();
    i16::from_be_bytes([bytes[2], bytes[3]])
}

fn java_byte(value: i16) -> i8 {
    i8::from_be_bytes([value.to_be_bytes()[1]])
}

#[cfg(test)]
#[path = "egg_minion_packet_tests.rs"]
mod egg_minion_packet_tests;

#[cfg(test)]
#[path = "monkey_packet_tests.rs"]
mod monkey_packet_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{
        ItemTemplateId, MapId, MobTemplateId, PlayerId, Position, SkillTemplateId, ZoneId,
    };
    use nro_world::{MapItem, WorldCompanion, WorldUpdate, ZoneKey};

    #[test]
    fn energy_shield_sends_status_to_observers_and_timer_to_owner() {
        let owner = PlayerId(101);
        let peer = PlayerId(102);
        let zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let applied = WorldEvent::EffectApplied {
            caster_id: owner,
            player_id: owner,
            zone,
            effect_id: 33,
            duration_ms: 15_000,
        };
        let status = Message::new(-124, vec![1, 0, 33, 0, 0, 0, 101, 0, 0, 0, 101]);
        let messages = encode_targeted_world_update(&WorldUpdate {
            recipients: vec![owner, peer],
            event: applied.clone(),
        })
        .unwrap();
        assert_eq!(
            messages,
            [
                TargetedMessage {
                    recipients: vec![owner, peer],
                    message: status.clone(),
                },
                TargetedMessage {
                    recipients: vec![owner],
                    message: Message::new(-106, vec![0x0e, 0xc8, 0, 15]),
                },
            ]
        );
        let replay = encode_targeted_world_update(&WorldUpdate {
            recipients: vec![peer],
            event: applied,
        })
        .unwrap();
        assert_eq!(
            replay,
            [TargetedMessage {
                recipients: vec![peer],
                message: status,
            }]
        );
        let removal = WorldUpdate {
            recipients: vec![owner, peer],
            event: WorldEvent::EffectRemoved {
                player_id: owner,
                zone,
                effect_id: 33,
            },
        };
        let clear_timer = WorldUpdate {
            recipients: vec![owner],
            event: WorldEvent::PlayerItemTimerChanged {
                player_id: owner,
                zone,
                icon_id: 3784,
                duration_ms: 0,
            },
        };
        assert_eq!(
            encode_targeted_world_update(&removal).unwrap(),
            [TargetedMessage {
                recipients: vec![owner, peer],
                message: Message::new(-124, vec![0, 0, 33, 0, 0, 0, 101]),
            }]
        );
        assert_eq!(
            encode_targeted_world_update(&clear_timer).unwrap(),
            [TargetedMessage {
                recipients: vec![owner],
                message: Message::new(-106, vec![0x0e, 0xc8, 0, 0]),
            }]
        );
    }

    #[test]
    fn broly_vitals_updates_publish_current_and_max_hp_to_every_observer() {
        let zone = ZoneKey {
            map_id: MapId(13),
            zone_id: ZoneId(0),
        };
        for boss_id in [-1, -2, -100_001, -100_002] {
            for refreshed in [false, true] {
                let event = if refreshed {
                    WorldEvent::BossVitalsRefreshed {
                        boss_id,
                        zone,
                        hp: 950_000,
                        max_hp: 1_010_000,
                    }
                } else {
                    WorldEvent::BossVitalsChanged {
                        boss_id,
                        zone,
                        hp: 950_000,
                        max_hp: 1_010_000,
                    }
                };
                let update = WorldUpdate {
                    recipients: vec![PlayerId(1), PlayerId(2)],
                    event,
                };
                let messages = encode_targeted_world_update(&update).unwrap();
                assert_eq!(messages.len(), 1);
                assert_eq!(messages[0].recipients, update.recipients);
                let message = &messages[0].message;
                assert_eq!(message.command, -30);
                let mut reader = message.reader();
                assert_eq!(reader.read_u8().unwrap(), 14);
                assert_eq!(reader.read_i32().unwrap(), boss_id);
                assert_eq!(reader.read_i32().unwrap(), 950_000);
                assert_eq!(reader.read_u8().unwrap(), 0);
                assert_eq!(reader.read_i32().unwrap(), 1_010_000);
                assert_eq!(reader.remaining(), 0);
            }
        }
    }

    fn map_item() -> MapItem {
        MapItem {
            id: 7,
            template_id: ItemTemplateId(18),
            template_name: "item 18".to_owned(),
            item_type: 12,
            quantity: 1,
            position: Position { x: 100, y: 200 },
            owner: Some(PlayerId(1)),
            clan_id: None,
            options: Vec::new(),
            created_at_ms: 0,
        }
    }

    #[test]
    fn encodes_java_mob_attack_and_alive_packets() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1)],
                event: WorldEvent::MobDamaged {
                    player_id: PlayerId(1),
                    skill_id: 4,
                    zone: ZoneKey {
                        map_id: MapId(0),
                        zone_id: ZoneId(0),
                    },
                    mob_index: 2,
                    mob_template_id: MobTemplateId(0),
                    mob_position: Position { x: 100, y: 200 },
                    mob_level: 1,
                    mob_max_hp: 1_000,
                    mob_max_potential: 500,
                    damage: 150,
                    hp_remaining: 850,
                    attacker_mp: 90,
                    critical: false,
                    satellite_intelligent: false,
                    died: false,
                    drops: Vec::new(),
                },
            }],
            location: None,
            map_items: Vec::new(),
        };
        let messages = encode_world_response(&response).unwrap();
        assert_eq!(messages[0], Message::new(54, vec![0, 0, 0, 1, 4, 2]));
        assert_eq!(
            messages[1],
            Message::new(
                -9,
                vec![2, 0, 0, 3, 82, 0, 0, 0, 150, 0, 255, 255, 255, 255]
            )
        );
    }

    #[test]
    fn satellite_vital_tick_uses_java_hp_and_mp_packets() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1)],
                event: WorldEvent::SatelliteVitalsRestored {
                    player_id: PlayerId(1),
                    zone: ZoneKey {
                        map_id: MapId(0),
                        zone_id: ZoneId(0),
                    },
                    hp: 60,
                    mp: 70,
                    hp_recovered: 10,
                    mp_recovered: 20,
                    combat_version: 0,
                },
            }],
            location: None,
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages.len(), 2);
        assert!(
            messages
                .iter()
                .all(|message| message.recipients == [PlayerId(1)])
        );
        let mut hp = messages[0].message.reader();
        assert_eq!(messages[0].message.command, -30);
        assert_eq!(hp.read_u8().unwrap(), 5);
        assert_eq!(hp.read_i32().unwrap(), 60);
        let mut mp = messages[1].message.reader();
        assert_eq!(messages[1].message.command, -30);
        assert_eq!(mp.read_u8().unwrap(), 6);
        assert_eq!(mp.read_i32().unwrap(), 70);
    }

    #[test]
    fn encodes_java_current_stamina_packet() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1)],
                event: WorldEvent::PlayerStaminaChanged {
                    player_id: PlayerId(1),
                    stamina: 999,
                },
            }],
            location: None,
            map_items: Vec::new(),
        };
        let messages = encode_world_response(&response).unwrap();
        assert_eq!(messages, [Message::new(-68, vec![3, 231])]);
    }

    #[test]
    fn cosmetic_companion_presence_matches_the_java_pet_envelope() {
        let companion = WorldCompanion::new(
            PlayerId(-310_720_021),
            PlayerId(1),
            Position { x: 90, y: 200 },
            2,
            1_302,
            1_303,
            1_304,
        )
        .unwrap();
        let message = encode_companion_presence(&companion).unwrap();
        assert_eq!(message.command, -5);
        let mut reader = message.reader();
        assert_eq!(reader.read_i32().unwrap(), -310_720_021);
        assert_eq!(reader.read_i32().unwrap(), -1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert!(!reader.read_bool().unwrap());
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.read_i8().unwrap(), 2);
        assert_eq!(reader.read_i8().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 1_302);
        assert_eq!(reader.read_utf().unwrap(), "$");
        assert_eq!(reader.read_i32().unwrap(), 500_000);
        assert_eq!(reader.read_i32().unwrap(), 500_000);
        assert_eq!(reader.read_i16().unwrap(), 1_303);
        assert_eq!(reader.read_i16().unwrap(), 1_304);
        assert_eq!(reader.read_u8().unwrap(), u8::MAX);
        assert_eq!(reader.read_i8().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), 90);
        assert_eq!(reader.read_i16().unwrap(), 200);
        assert_eq!(reader.remaining(), 16);
    }

    #[test]
    fn companion_world_events_use_java_presence_move_appearance_and_exit_packets() {
        let zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let response = WorldResponse {
            updates: vec![
                WorldUpdate {
                    recipients: vec![PlayerId(1)],
                    event: WorldEvent::CompanionJoined {
                        master_id: PlayerId(1),
                        companion_id: PlayerId(-310_720_021),
                        zone,
                        position: Position { x: 90, y: 200 },
                        name: "$".to_owned(),
                        gender: 2,
                        head: 1_302,
                        body: 1_303,
                        leg: 1_304,
                        level: 0,
                        hp: 500_000,
                        max_hp: 500_000,
                        pk_type: 0,
                        flag: 0,
                    },
                },
                WorldUpdate {
                    recipients: vec![PlayerId(1)],
                    event: WorldEvent::CompanionMoved {
                        master_id: PlayerId(1),
                        companion_id: PlayerId(-310_720_021),
                        zone,
                        position: Position { x: 140, y: 200 },
                    },
                },
                WorldUpdate {
                    recipients: vec![PlayerId(1)],
                    event: WorldEvent::CompanionAppearanceChanged {
                        master_id: PlayerId(1),
                        companion_id: PlayerId(-310_720_021),
                        zone,
                        head: 1_305,
                        body: 1_306,
                        leg: 1_307,
                    },
                },
                WorldUpdate {
                    recipients: vec![PlayerId(1)],
                    event: WorldEvent::CompanionLeft {
                        master_id: PlayerId(1),
                        companion_id: PlayerId(-310_720_021),
                        zone,
                    },
                },
            ],
            location: None,
            map_items: Vec::new(),
        };
        let messages = encode_world_response(&response).unwrap();
        assert_eq!(
            messages
                .iter()
                .map(|message| message.command)
                .collect::<Vec<_>>(),
            [-5, -7, -90, -6]
        );
    }

    #[test]
    fn player_and_pet_flag_change_follow_java_packet_order() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1), PlayerId(2)],
                event: WorldEvent::PlayerFlagChanged {
                    player_id: PlayerId(1),
                    pet_id: Some(PlayerId(-1)),
                    zone: ZoneKey {
                        map_id: MapId(0),
                        zone_id: ZoneId(0),
                    },
                    flag: 8,
                },
            }],
            location: None,
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages.len(), 4);
        assert!(
            messages
                .iter()
                .all(|message| message.recipients == [PlayerId(1), PlayerId(2)])
        );
        assert_eq!(
            messages
                .into_iter()
                .map(|message| message.message)
                .collect::<Vec<_>>(),
            [
                Message::new(-103, vec![1, 0, 0, 0, 1, 8]),
                Message::new(-103, vec![2, 8, 9, 27]),
                Message::new(-103, vec![1, 255, 255, 255, 255, 8]),
                Message::new(-103, vec![2, 8, 9, 27]),
            ]
        );
    }

    #[test]
    fn pet_join_move_and_mob_attack_match_java_player_envelopes() {
        let zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let response = WorldResponse {
            updates: vec![
                WorldUpdate {
                    recipients: vec![PlayerId(1), PlayerId(2)],
                    event: WorldEvent::PetJoined {
                        master_id: PlayerId(1),
                        pet_id: PlayerId(-1),
                        zone,
                        position: Position { x: 50, y: 200 },
                        name: "Disciple".to_owned(),
                        gender: 2,
                        head: 303,
                        body: 57,
                        leg: 58,
                        level: 3,
                        aura: -1,
                        flag_bag: -1,
                        mount_id: 0,
                        spaceship_model: 0,
                        actor: nro_world::PetActorContext::for_encoding(zone),
                        hp: 90,
                        max_hp: 100,
                        pk_type: 0,
                        flag: 0,
                    },
                },
                WorldUpdate {
                    recipients: vec![PlayerId(1), PlayerId(2)],
                    event: WorldEvent::PetMoved {
                        master_id: PlayerId(1),
                        pet_id: PlayerId(-1),
                        zone,
                        position: Position { x: 75, y: 200 },
                    },
                },
                WorldUpdate {
                    recipients: vec![PlayerId(1), PlayerId(2)],
                    event: WorldEvent::PetMobDamaged {
                        master_id: PlayerId(1),
                        pet_id: PlayerId(-1),
                        skill_template_id: SkillTemplateId(0),
                        skill_index: 0,
                        skill_id: 4,
                        used_at_ms: 500,
                        zone,
                        mob_index: 2,
                        mob_template_id: MobTemplateId(0),
                        mob_position: Position { x: 100, y: 200 },
                        mob_level: 1,
                        mob_max_hp: 1_000,
                        mob_max_potential: 500,
                        damage: 150,
                        hp_remaining: 850,
                        pet_mp: 90,
                        critical: false,
                        died: false,
                        drops: Vec::new(),
                    },
                },
            ],
            location: Some(zone),
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages.len(), 4);
        assert!(
            messages
                .iter()
                .all(|message| message.recipients == [PlayerId(1), PlayerId(2)])
        );

        let mut joined = messages[0].message.reader();
        assert_eq!(messages[0].message.command, -5);
        assert_eq!(joined.read_i32().unwrap(), -1);
        assert_eq!(joined.read_i32().unwrap(), -1);
        assert_eq!(joined.read_u8().unwrap(), 3);
        assert!(!joined.read_bool().unwrap());
        assert_eq!(joined.read_u8().unwrap(), 0);
        assert_eq!(joined.read_i8().unwrap(), 2);
        assert_eq!(joined.read_i8().unwrap(), 2);
        assert_eq!(joined.read_i16().unwrap(), 303);
        assert_eq!(joined.read_utf().unwrap(), "Disciple");
        assert_eq!(joined.read_i32().unwrap(), 90);
        assert_eq!(joined.read_i32().unwrap(), 100);
        assert_eq!(joined.read_i16().unwrap(), 57);
        assert_eq!(joined.read_i16().unwrap(), 58);
        assert_eq!(joined.read_u8().unwrap(), u8::MAX);
        assert_eq!(joined.read_i8().unwrap(), -1);
        assert_eq!(joined.read_i16().unwrap(), 50);
        assert_eq!(joined.read_i16().unwrap(), 200);
        assert_eq!(joined.read_i16().unwrap(), 0);
        assert_eq!(joined.read_i16().unwrap(), 0);
        assert_eq!(joined.read_u8().unwrap(), 0);
        assert_eq!(joined.read_i8().unwrap(), 0);
        assert_eq!(joined.read_u8().unwrap(), 0);
        assert_eq!(joined.read_i16().unwrap(), -1);
        assert_eq!(joined.read_i8().unwrap(), 0);
        assert_eq!(joined.read_u8().unwrap(), 0);
        assert_eq!(joined.read_i16().unwrap(), -1);
        assert_eq!(joined.read_i8().unwrap(), -1);
        assert_eq!(joined.read_i16().unwrap(), -1);
        assert_eq!(joined.remaining(), 0);

        assert_eq!(
            messages[1].message,
            Message::new(-7, vec![255, 255, 255, 255, 0, 75, 0, 200])
        );
        assert_eq!(
            messages[2].message,
            Message::new(54, vec![255, 255, 255, 255, 4, 2])
        );
        assert_eq!(
            messages[3].message,
            Message::new(
                -9,
                vec![2, 0, 0, 3, 82, 0, 0, 0, 150, 0, 255, 255, 255, 255]
            )
        );
    }

    #[test]
    fn pet_go_home_departure_uses_the_java_player_exit_packet() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1), PlayerId(2)],
                event: WorldEvent::PetLeft {
                    master_id: PlayerId(1),
                    pet_id: PlayerId(-1),
                    zone: ZoneKey {
                        map_id: MapId(21),
                        zone_id: ZoneId(0),
                    },
                    actor: nro_world::PetActorContext::for_encoding(ZoneKey {
                        map_id: MapId(21),
                        zone_id: ZoneId(0),
                    }),
                },
            }],
            location: None,
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].recipients, [PlayerId(1), PlayerId(2)]);
        assert_eq!(
            messages[0].message,
            Message::new(-6, vec![255, 255, 255, 255])
        );
    }

    #[test]
    fn pet_home_patrol_chat_uses_the_java_private_chat_packet() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1)],
                event: WorldEvent::PetHomePatrolChat {
                    master_id: PlayerId(1),
                    pet_id: PlayerId(-1),
                    zone: ZoneKey {
                        map_id: MapId(21),
                        zone_id: ZoneId(0),
                    },
                },
            }],
            location: None,
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].recipients, [PlayerId(1)]);
        assert_eq!(messages[0].message.command, 44);
        let mut reader = messages[0].message.reader();
        assert_eq!(reader.read_i32().unwrap(), -1);
        assert_eq!(
            reader.read_utf().unwrap(),
            "L\u{00e0} do b\u{1ea1}n kh\u{00f4}ng ch\u{01a1}i \u{0111}\u{1ed3} \u{0111}\u{1ea5}y b\u{1ea1}n \u{1ea1}!"
        );
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn pet_empty_ki_chat_preserves_vietnamese_text_and_zone_recipients() {
        let text =
            "S\u{01b0} ph\u{1ee5} \u{01a1}i cho con \u{0111}\u{1ead}u th\u{1ea7}n nh\u{00e9}";
        let update = WorldUpdate {
            recipients: vec![PlayerId(1), PlayerId(2)],
            event: WorldEvent::PetChat {
                pet_id: PlayerId(-1),
                zone: ZoneKey {
                    map_id: MapId(0),
                    zone_id: ZoneId(0),
                },
                text: text.to_owned(),
            },
        };
        let messages = encode_targeted_world_update(&update).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].recipients, [PlayerId(1), PlayerId(2)]);
        assert_eq!(messages[0].message.command, 44);
        let mut reader = messages[0].message.reader();
        assert_eq!(reader.read_i32().unwrap(), -1);
        assert_eq!(reader.read_utf().unwrap(), text);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn mob_damage_targets_victim_and_observers_with_java_packets() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1), PlayerId(2)],
                event: WorldEvent::PlayerDamaged {
                    attacker_id: None,
                    skill_id: None,
                    source_mob_index: Some(3),
                    target_id: PlayerId(1),
                    zone: ZoneKey {
                        map_id: MapId(0),
                        zone_id: ZoneId(0),
                    },
                    damage: 10,
                    hp_remaining: 70,
                    attacker_mp: None,
                    critical: false,
                    died: false,
                    combat_version: 0,
                    session_id: 1,
                },
            }],
            location: None,
            map_items: Vec::new(),
        };
        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[0].recipients, [PlayerId(1)]);
        assert_eq!(messages[0].message, Message::new(-11, vec![3, 0, 0, 0, 10]));
        assert_eq!(messages[1].recipients, [PlayerId(2)]);
        assert_eq!(
            messages[1].message,
            Message::new(-10, vec![3, 0, 0, 0, 1, 0, 0, 0, 70])
        );
    }

    #[test]
    fn mob_damage_to_pet_only_broadcasts_the_java_observer_packet() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1), PlayerId(2)],
                event: WorldEvent::PetDamaged {
                    master_id: PlayerId(1),
                    pet_id: PlayerId(-1),
                    source_mob_index: 3,
                    zone: ZoneKey {
                        map_id: MapId(0),
                        zone_id: ZoneId(0),
                    },
                    damage: 10,
                    hp_remaining: 70,
                    died: false,
                    combat_version: 0,
                },
            }],
            location: None,
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].recipients, [PlayerId(1), PlayerId(2)]);
        assert_eq!(
            messages[0].message,
            Message::new(-10, vec![3, 255, 255, 255, 255, 0, 0, 0, 70])
        );
        assert!(
            messages
                .iter()
                .all(|targeted| targeted.message.command != -11)
        );
    }

    #[test]
    fn pet_player_damage_reuses_the_java_attack_player_packet_with_negative_pet_id() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1), PlayerId(2)],
                event: WorldEvent::PetPlayerDamaged {
                    master_id: PlayerId(1),
                    pet_id: PlayerId(-1),
                    skill_template_id: SkillTemplateId(0),
                    skill_index: 0,
                    skill_id: 4,
                    used_at_ms: 10,
                    zone: ZoneKey {
                        map_id: MapId(0),
                        zone_id: ZoneId(0),
                    },
                    target_id: PlayerId(2),
                    damage: 10,
                    hp_remaining: 90,
                    pet_mp: 99,
                    critical: false,
                    died: false,
                    combat_version: 0,
                    session_id: 1,
                },
            }],
            location: None,
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].recipients, [PlayerId(1), PlayerId(2)]);
        assert_eq!(messages[0].message.command, -60);
        let mut reader = messages[0].message.reader();
        assert_eq!(reader.read_i32().unwrap(), -1);
        assert_eq!(reader.read_i8().unwrap(), 4);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i32().unwrap(), 2);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i32().unwrap(), 10);
        assert!(!reader.read_bool().unwrap());
        assert!(!reader.read_bool().unwrap());
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn player_damage_to_pet_uses_the_same_java_packet_with_negative_target_id() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1), PlayerId(2)],
                event: WorldEvent::PlayerPetDamaged {
                    attacker_id: PlayerId(1),
                    master_id: PlayerId(2),
                    pet_id: PlayerId(-2),
                    skill_id: 4,
                    zone: ZoneKey {
                        map_id: MapId(0),
                        zone_id: ZoneId(0),
                    },
                    damage: 10,
                    hp_remaining: 90,
                    attacker_mp: 99,
                    critical: false,
                    died: false,
                    combat_version: 0,
                },
            }],
            location: None,
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].message.command, -60);
        let mut reader = messages[0].message.reader();
        assert_eq!(reader.read_i32().unwrap(), 1);
        assert_eq!(reader.read_i8().unwrap(), 4);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i32().unwrap(), -2);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i32().unwrap(), 10);
        assert!(!reader.read_bool().unwrap());
        assert!(!reader.read_bool().unwrap());
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn pk_change_uses_java_subcommand_thirty_five() {
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![PlayerId(1), PlayerId(2)],
                event: WorldEvent::PlayerPkChanged {
                    player_id: PlayerId(1),
                    zone: ZoneKey {
                        map_id: MapId(0),
                        zone_id: ZoneId(0),
                    },
                    pk_type: 5,
                    flag: 0,
                },
            }],
            location: None,
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].message.command, -30);
        assert_eq!(messages[0].message.payload, vec![35, 0, 0, 0, 1, 5]);
    }

    #[test]
    fn movement_excludes_the_actor_and_leave_reaches_remaining_players() {
        let zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let response = WorldResponse {
            updates: vec![
                WorldUpdate {
                    recipients: vec![PlayerId(1), PlayerId(2)],
                    event: WorldEvent::PlayerMoved {
                        player_id: PlayerId(1),
                        zone,
                        position: Position { x: 100, y: 200 },
                    },
                },
                WorldUpdate {
                    recipients: vec![PlayerId(2)],
                    event: WorldEvent::PlayerLeft {
                        player_id: PlayerId(1),
                        zone,
                        actor: nro_world::PlayerActorContext::for_encoding(zone),
                    },
                },
                WorldUpdate {
                    recipients: vec![PlayerId(1), PlayerId(2)],
                    event: WorldEvent::PlayerRevived {
                        player_id: PlayerId(1),
                        zone,
                        hp: 100,
                        mp: 50,
                        position: Position { x: 100, y: 200 },
                        combat_version: 0,
                    },
                },
            ],
            location: None,
            map_items: Vec::new(),
        };
        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(messages[0].recipients, [PlayerId(2)]);
        assert_eq!(messages[0].message.command, -7);
        assert_eq!(messages[1].recipients, [PlayerId(2)]);
        assert_eq!(messages[1].message, Message::new(-6, vec![0, 0, 0, 1]));
        assert_eq!(messages[2].recipients, [PlayerId(1), PlayerId(2)]);
        assert_eq!(messages[2].message.command, -30);
        assert_eq!(messages[2].message.payload[0], 15);
    }

    #[test]
    fn map_item_drop_pick_disappear_and_mob_death_match_java_packets() {
        let zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let item = map_item();
        let response = WorldResponse {
            updates: vec![
                WorldUpdate {
                    recipients: vec![PlayerId(1), PlayerId(2)],
                    event: WorldEvent::MapItemDropped {
                        zone,
                        item: item.clone(),
                    },
                },
                WorldUpdate {
                    recipients: vec![PlayerId(1), PlayerId(2)],
                    event: WorldEvent::MapItemPicked {
                        player_id: PlayerId(1),
                        zone,
                        item: item.clone(),
                    },
                },
                WorldUpdate {
                    recipients: vec![PlayerId(1), PlayerId(2)],
                    event: WorldEvent::MapItemDisappeared {
                        zone,
                        item_id: item.id,
                    },
                },
                WorldUpdate {
                    recipients: vec![PlayerId(1), PlayerId(2)],
                    event: WorldEvent::MobDamaged {
                        player_id: PlayerId(1),
                        skill_id: 4,
                        zone,
                        mob_index: 2,
                        mob_template_id: MobTemplateId(0),
                        mob_position: Position { x: 100, y: 200 },
                        mob_level: 1,
                        mob_max_hp: 1_000,
                        mob_max_potential: 500,
                        damage: 50,
                        hp_remaining: 0,
                        attacker_mp: 90,
                        critical: false,
                        satellite_intelligent: false,
                        died: true,
                        drops: vec![item],
                    },
                },
            ],
            location: None,
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(
            messages[0].message,
            Message::new(68, vec![0, 7, 0, 18, 0, 100, 0, 200, 0, 0, 0, 3])
        );
        assert_eq!(messages[1].recipients, [PlayerId(2)]);
        assert_eq!(
            messages[1].message,
            Message::new(-19, vec![0, 7, 0, 0, 0, 1])
        );
        assert_eq!(messages[2].message, Message::new(-21, vec![0, 7]));
        assert_eq!(messages[3].message.command, 54);
        assert_eq!(messages[4].message.command, -12);
        assert_eq!(messages[4].message.payload[6], 1);
        assert_eq!(
            &messages[4].message.payload[7..],
            &[0, 7, 0, 18, 0, 100, 0, 200, 0, 0, 0, 1]
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn boss_presence_chat_movement_and_combat_use_java_player_packets() {
        let zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let recipients = vec![PlayerId(1), PlayerId(2)];
        let response = WorldResponse {
            updates: vec![
                WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossJoined {
                        boss_id: -28,
                        zone,
                        position: Position { x: 100, y: 200 },
                        name: "Boss".to_owned(),
                        gender: 1,
                        head: 10,
                        body: 11,
                        leg: 12,
                        flag_bag: 83,
                        aura: 7,
                        effect_front: 2,
                        pk_type: 5,
                        flag: 1,
                        phase_index: 0,
                        hp: 900,
                        max_hp: 1_000,
                    },
                },
                WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossMoved {
                        boss_id: -28,
                        zone,
                        position: Position { x: 120, y: 200 },
                    },
                },
                WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossChat {
                        boss_id: -28,
                        zone,
                        text: "Fight".to_owned(),
                    },
                },
                WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossDamaged {
                        player_id: PlayerId(1),
                        boss_id: -28,
                        boss_name: "Boss".to_owned(),
                        boss_position: Position { x: 120, y: 200 },
                        skill_id: 4,
                        zone,
                        phase_index: 0,
                        boss_max_hp: 1_000,
                        damage: 100,
                        hp_remaining: 800,
                        attacker_mp: 90,
                        critical: true,
                        died: false,
                    },
                },
                WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::PetBossDamaged {
                        master_id: PlayerId(1),
                        pet_id: PlayerId(-1),
                        skill_template_id: SkillTemplateId(0),
                        skill_index: 0,
                        skill_id: 5,
                        used_at_ms: 10,
                        zone,
                        boss_id: -28,
                        boss_name: "Boss".to_owned(),
                        boss_position: Position { x: 120, y: 200 },
                        phase_index: 0,
                        boss_max_hp: 1_000,
                        damage: 50,
                        hp_remaining: 750,
                        pet_mp: 80,
                        critical: false,
                        died: false,
                    },
                },
                WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossPlayerDamaged {
                        boss_id: -28,
                        skill_id: 6,
                        target_id: PlayerId(2),
                        zone,
                        damage: 25,
                        hp_remaining: 75,
                        critical: false,
                        died: false,
                        combat_version: 0,
                        session_id: 1,
                    },
                },
                WorldUpdate {
                    recipients,
                    event: WorldEvent::BossLeft { boss_id: -28, zone },
                },
            ],
            location: Some(zone),
            map_items: Vec::new(),
        };

        let messages = encode_targeted_world_response(&response).unwrap();
        assert_eq!(
            messages
                .iter()
                .map(|targeted| targeted.message.command)
                .collect::<Vec<_>>(),
            [-5, -7, 44, -60, -60, -60, -30, -6]
        );

        let mut presence = messages[0].message.reader();
        assert_eq!(presence.read_i32().unwrap(), -28);
        assert_eq!(presence.read_i32().unwrap(), -1);
        assert_eq!(presence.read_u8().unwrap(), 0);
        assert!(!presence.read_bool().unwrap());
        assert_eq!(presence.read_i8().unwrap(), 5);
        assert_eq!(presence.read_i8().unwrap(), 1);
        assert_eq!(presence.read_i8().unwrap(), 1);
        assert_eq!(presence.read_i16().unwrap(), 10);
        assert_eq!(presence.read_utf().unwrap(), "Boss");
        assert_eq!(presence.read_i32().unwrap(), 900);
        assert_eq!(presence.read_i32().unwrap(), 1_000);
        assert_eq!(presence.read_i16().unwrap(), 11);
        assert_eq!(presence.read_i16().unwrap(), 12);
        assert_eq!(presence.read_i8().unwrap(), 83);

        assert_eq!(
            messages[1].message,
            Message::new(-7, vec![255, 255, 255, 228, 0, 120, 0, 200])
        );
        let mut chat = messages[2].message.reader();
        assert_eq!(chat.read_i32().unwrap(), -28);
        assert_eq!(chat.read_utf().unwrap(), "Fight");

        let mut player_hit = messages[3].message.reader();
        assert_eq!(player_hit.read_i32().unwrap(), 1);
        assert_eq!(player_hit.read_i8().unwrap(), 4);
        assert_eq!(player_hit.read_u8().unwrap(), 1);
        assert_eq!(player_hit.read_i32().unwrap(), -28);
        assert_eq!(
            messages[7].message,
            Message::new(-6, vec![255, 255, 255, 228])
        );
    }

    #[test]
    fn broly_player_hits_publish_authoritative_owner_hp_after_the_damage_animation() {
        let target_id = PlayerId(10_000);
        let observer_id = PlayerId(10_001);
        for hp_remaining in [1_050_659, 0] {
            for target_present in [false, true] {
                let mut recipients = vec![observer_id];
                if target_present {
                    recipients.push(target_id);
                }
                let update = WorldUpdate {
                    recipients,
                    event: WorldEvent::BossPlayerDamaged {
                        boss_id: -1,
                        skill_id: 4,
                        target_id,
                        zone: ZoneKey {
                            map_id: MapId(0),
                            zone_id: ZoneId(0),
                        },
                        damage: 100_000,
                        hp_remaining,
                        critical: false,
                        died: hp_remaining == 0,
                        combat_version: 1,
                        session_id: 1,
                    },
                };
                let packets = encode_targeted_world_update(&update).unwrap();
                assert_eq!(packets.len(), if target_present { 2 } else { 1 });
                assert_eq!(packets[0].message.command, -60);
                if target_present {
                    assert_eq!(packets[1].recipients, [target_id]);
                    assert_eq!(packets[1].message.command, -30);
                    let mut reader = packets[1].message.reader();
                    assert_eq!(reader.read_u8().unwrap(), 5);
                    assert_eq!(reader.read_i32().unwrap(), hp_remaining as i32);
                    assert_eq!(reader.remaining(), 0);
                }
            }
        }
    }

    #[test]
    fn encodes_special_skill_9_charged_and_fired_packets_for_all_three_planets() {
        let zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for (template_id, expected_pose) in [(24, 1_u8), (25, 2), (26, 3)] {
            let charged = WorldUpdate {
                recipients: vec![PlayerId(100)],
                event: WorldEvent::SpecialSkillCharged {
                    player_id: PlayerId(100),
                    template_id: nro_domain::SkillTemplateId(template_id),
                    zone,
                    dir: -1,
                    time_gong_ms: 2_000,
                    type_item: 0,
                },
            };
            let packets = encode_targeted_world_update(&charged).unwrap();
            assert_eq!(packets.len(), 1);
            assert_eq!(packets[0].message.command, -45);
            let mut r = packets[0].message.reader();
            assert_eq!(r.read_u8().unwrap(), 20);
            assert_eq!(r.read_i32().unwrap(), 100);
            assert_eq!(r.read_i16().unwrap(), template_id);
            assert_eq!(r.read_u8().unwrap(), expected_pose);
            assert_eq!(r.read_i8().unwrap(), -1);
            assert_eq!(r.read_i16().unwrap(), 2_000);
            assert_eq!(r.read_u8().unwrap(), 0);
            assert_eq!(r.read_i8().unwrap(), 1);
            assert_eq!(r.read_i8().unwrap(), 0);
            assert_eq!(r.remaining(), 0);
        }

        let fired = WorldUpdate {
            recipients: vec![PlayerId(100)],
            event: WorldEvent::SpecialSkillFired {
                player_id: PlayerId(100),
                template_id: nro_domain::SkillTemplateId(26),
                zone,
                x: 350,
                y: 336,
                dir: 1,
                duration_ms: 5_000,
                range: 95,
                type_item: 2,
                targets: vec![
                    nro_world::WorldSkillTarget::Mob(3),
                    nro_world::WorldSkillTarget::Player(PlayerId(200)),
                    nro_world::WorldSkillTarget::Boss(-4000024),
                ],
            },
        };
        let packets = encode_targeted_world_update(&fired).unwrap();
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].message.command, -45);
        let mut r = packets[0].message.reader();
        assert_eq!(r.read_u8().unwrap(), 21);
        assert_eq!(r.read_i32().unwrap(), 100);
        assert_eq!(r.read_i16().unwrap(), 26);
        assert_eq!(r.read_i16().unwrap(), 350);
        assert_eq!(r.read_i16().unwrap(), 336);
        assert_eq!(r.read_i16().unwrap(), 5_000);
        assert_eq!(r.read_i16().unwrap(), 95);
        assert_eq!(r.read_i8().unwrap(), 2);
        assert_eq!(r.read_u8().unwrap(), 3);
        assert_eq!(r.read_u8().unwrap(), 0);
        assert_eq!(r.read_u8().unwrap(), 3);
        assert_eq!(r.read_u8().unwrap(), 1);
        assert_eq!(r.read_i32().unwrap(), 200);
        assert_eq!(r.read_u8().unwrap(), 1);
        assert_eq!(r.read_i32().unwrap(), -4000024);
        assert_eq!(r.read_i8().unwrap(), 2);
        assert_eq!(r.remaining(), 0);
    }
}
