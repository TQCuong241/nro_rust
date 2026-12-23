use crate::{assets::AssetStore, mob::MobSprite, network::NetworkSession, state::GameState};
use nro_protocol::{Message, MessageReader, MessageWriter, ProtocolError};
use crate::web_fs as fs;

#[derive(Clone, Debug)]
pub struct WorldEffect {
    pub id: i16,
    pub x: i16,
    pub y: i16,
    pub mob: Option<u8>,
    pub character: Option<i32>,
    pub offset_y: i16,
    pub actor_space: bool,
    pub frame: usize,
    pub position: usize,
    pub loops: u16,
    pub flipped: bool,
    pub done: bool,
    pub layer: Option<i8>,
    pub attached: bool,
    pub stand_only: bool,
    pub status_driven: bool,
    pub bag_accessory: bool,
    pub infinite: bool,
    pub loop_pause: u16,
    pause: u16,
    idle_ticks: u16,
}

impl WorldEffect {
    pub fn new(id: i16, x: i16, y: i16, loops: u16) -> Self {
        Self {
            id,
            x,
            y,
            mob: None,
            character: None,
            offset_y: 0,
            actor_space: false,
            frame: 0,
            position: 0,
            loops: loops.max(1),
            flipped: false,
            done: false,
            layer: None,
            attached: false,
            stand_only: false,
            status_driven: id == 78,
            bag_accessory: false,
            infinite: false,
            loop_pause: 1,
            pause: 0,
            idle_ticks: 0,
        }
    }

    pub fn expire_if_missing_asset(&mut self) {
        if self.infinite || self.attached || self.done {
            return;
        }
        self.idle_ticks = self.idle_ticks.saturating_add(1);
        if self.idle_ticks > 300 {
            self.done = true;
        }
    }

    pub fn update(&mut self, frames: &[usize]) {
        if self.done {
            return;
        }
        if frames.is_empty() {
            self.expire_if_missing_asset();
            return;
        }
        self.idle_ticks = 0;
        if self.position >= frames.len() {
            self.pause = self.pause.saturating_add(1);
            if self.pause < self.loop_pause {
                return;
            }
            self.pause = 0;
            if !self.infinite {
                self.loops = self.loops.saturating_sub(1);
                if self.loops == 0 {
                    self.done = true;
                    return;
                }
            }
            self.position = 0;
        }
        self.frame = frames[self.position];
        self.position += 1;
    }

    pub fn paint_y(&self, anchor_y: i16, actor_offset: i16) -> i16 {
        anchor_y + self.offset_y - if self.actor_space { 0 } else { actor_offset }
    }

    fn packet_options(&mut self, layer: i8, loops: i8, count: i16) {
        self.layer = Some(layer);
        self.loops = if count == -1 { 1 } else { loops.max(1) as u16 };
        self.infinite = loops == -1 && count != -1;
        self.loop_pause = count.max(1) as u16;
        self.actor_space = !matches!(layer, 1..=3);
    }
}

pub fn handle_attached(state: &mut GameState, message: &Message) -> Result<(), ProtocolError> {
    let mut reader = message.reader();
    let action = reader.read_u8()?;
    let actor = reader.read_i32()?;
    let id = if action <= 1 {
        Some(reader.read_i16()?)
    } else {
        None
    };
    if let Some(id) = id {
        if id < 0 {
            return Err(ProtocolError::InvalidFrame("negative attached effect"));
        }
    }
    match action {
        0 => {
            let layer = reader.read_i8()?;
            let loops = reader.read_i8()?;
            let count = reader.read_i16()?;
            let stand = reader.read_i8()?;
            let Some(owner) = crate::special_skills::actor(state, actor) else {
                return Ok(());
            };
            let id = id.unwrap();
            let mut effect = WorldEffect::new(id, owner.x, owner.y, 1);
            effect.packet_options(layer, loops, count);
            effect.character = Some(actor);
            effect.attached = true;
            effect.stand_only = stand == 0;
            state
                .world_effects
                .retain(|old| !(old.attached && old.character == Some(actor) && old.id == id));
            state.world_effects.push(effect);
        }
        1 | 2 => state.world_effects.retain(|effect| {
            !(effect.attached
                && effect.character == Some(actor)
                && (action == 2 || Some(effect.id) == id))
        }),
        _ => {
            return Err(ProtocolError::InvalidFrame(
                "invalid attached effect action",
            ));
        }
    }
    Ok(())
}

pub fn handle_positioned(state: &mut GameState, message: &Message) -> Result<(), ProtocolError> {
    let mut reader = message.reader();
    let loops = reader.read_i8()?;
    let layer = reader.read_i8()?;
    let id = i16::from(reader.read_u8()?);
    let x = reader.read_i16()?;
    let y = reader.read_i16()?;
    let count = if reader.remaining() > 0 {
        reader.read_i16()?
    } else {
        -1
    };
    let mut effect = WorldEffect::new(id, x, y, 1);
    effect.packet_options(layer, loops, count);
    state.world_effects.push(effect);
    Ok(())
}

fn blob<'reader>(reader: &mut MessageReader<'reader>) -> Result<&'reader [u8], ProtocolError> {
    let length = usize::try_from(reader.read_i32()?)
        .map_err(|_| ProtocolError::InvalidFrame("negative effect length"))?;
    let remainder = reader.read_remaining();
    let Some((bytes, tail)) = remainder.split_at_checked(length) else {
        return Err(ProtocolError::UnexpectedEof {
            needed: length,
            remaining: remainder.len(),
        });
    };
    *reader = MessageReader::new(tail);
    Ok(bytes)
}

pub fn decode_packet(payload: &[u8], zoom: u8) -> Result<(i16, MobSprite), ProtocolError> {
    let (id, sprite, _) = decode_with_status(payload, zoom)?;
    Ok((id, sprite))
}

fn decode_with_status(
    payload: &[u8],
    zoom: u8,
) -> Result<(i16, MobSprite, Vec<Vec<usize>>), ProtocolError> {
    let mut reader = MessageReader::new(payload);
    let id = reader.read_i16()?;
    if id < 0 {
        return Err(ProtocolError::InvalidFrame("negative effect ID"));
    }
    let data = blob(&mut reader)?;
    let read_type = reader.read_u8()?;
    let image = blob(&mut reader)?;
    let mut packet = MessageWriter::new();
    packet.write_u8(0);
    packet.write_u8(read_type);
    packet.write_i32(data.len() as i32);
    packet.write_bytes(data);
    packet.write_i32(image.len() as i32);
    packet.write_bytes(image);
    let sprite = MobSprite::from_packet(&packet.into_message(11).payload, zoom)?;
    if sprite
        .data
        .frame_order
        .iter()
        .filter(|frame| **frame >= 0)
        .any(|frame| *frame as usize >= sprite.data.frames.len())
    {
        return Err(ProtocolError::InvalidFrame(
            "invalid effect animation frame",
        ));
    }
    let mut sequences = Vec::new();
    if id == 78 && reader.remaining() > 0 {
        let count = reader.read_u8()?;
        for _ in 0..count {
            let length = reader.read_u8()?;
            let mut sequence = Vec::with_capacity(usize::from(length));
            for _ in 0..length {
                let frame = usize::try_from(reader.read_i16()?)
                    .map_err(|_| ProtocolError::InvalidFrame("negative status effect frame"))?;
                if frame >= sprite.data.frames.len() {
                    return Err(ProtocolError::InvalidFrame("invalid status effect frame"));
                }
                sequence.push(frame);
            }
            sequences.push(sequence);
        }
    } else if id >= 201 {
        let mut rows: Vec<Option<Vec<usize>>> = vec![None; 16];
        let mut sequence = Vec::new();
        for &frame in &sprite.data.frame_order {
            if frame >= 0 {
                sequence.push(frame as usize);
            } else if frame <= -500 {
                let index = usize::from(frame.unsigned_abs() - 500);
                let Some(row) = rows.get_mut(index) else {
                    return Err(ProtocolError::InvalidFrame("invalid effect status marker"));
                };
                *row = Some(std::mem::take(&mut sequence));
            }
        }
        let fallback = rows[2].clone().unwrap_or_else(|| vec![0]);
        sequences = rows
            .into_iter()
            .map(|row| row.unwrap_or_else(|| fallback.clone()))
            .collect();
    }
    Ok((id, sprite, sequences))
}

impl AssetStore {
    fn insert_world_effect(&mut self, id: i16, sprite: MobSprite, sequences: Vec<Vec<usize>>) {
        self.world_effect_status_orders.insert(id, sequences);
        self.world_effect_sprites.insert(id, sprite);
        self.missing_world_effects.remove(&id);
        self.requested_world_effects.remove(&id);
    }

    pub fn store_world_effect(&mut self, payload: &[u8]) -> Result<i16, ProtocolError> {
        let (id, sprite, sequences) = decode_with_status(payload, self.zoom_level)?;
        self.insert_world_effect(id, sprite, sequences);
        let _ = fs::write(
            self.cache_dir
                .join(format!("x{}_effect_{id}", self.zoom_level)),
            payload,
        );
        Ok(id)
    }

    pub fn get_world_effect(&mut self, id: i16) -> Option<&mut MobSprite> {
        if !self.world_effect_sprites.contains_key(&id) && !self.missing_world_effects.contains(&id)
        {
            let cached = fs::read(
                self.cache_dir
                    .join(format!("x{}_effect_{id}", self.zoom_level)),
            )
            .ok();
            if let Some(payload) = cached {
                if let Ok((cached_id, sprite, sequences)) =
                    decode_with_status(&payload, self.zoom_level)
                {
                    if cached_id == id {
                        self.insert_world_effect(cached_id, sprite, sequences);
                    }
                }
            }
            if !self.world_effect_sprites.contains_key(&id) {
                let template = if (42..=46).contains(&id) { 106 } else { id };
                let local = self
                    .server_data_dir
                    .as_ref()
                    .and_then(|root| {
                        Some((
                            fs::read(root.join(format!("effdata/DataEffect_{template}"))).ok()?,
                            fs::read(root.join(format!(
                                "effect/x{}/ImgEffect_{template}.png",
                                self.zoom_level
                            )))
                            .ok()?,
                        ))
                    })
                    .or_else(|| {
                        let root = self.resource_dir.clone().or_else(|| {
                            self.unity_resources_dir
                                .as_ref()
                                .map(|root| root.join(format!("res/x{}", self.zoom_level)))
                        })?;
                        let data_path = root.join(format!("effectdata/{template}/data"));
                        let data = fs::read(&data_path)
                            .or_else(|_| fs::read(data_path.with_extension("bytes")))
                            .ok()?;
                        let image =
                            fs::read(root.join(format!("effectdata/{template}/img.png"))).ok()?;
                        Some((data, image))
                    });
                if let Some((data, image)) = local {
                    let mut writer = MessageWriter::new();
                    writer.write_i16(id);
                    writer.write_i32(data.len() as i32);
                    writer.write_bytes(&data);
                    writer.write_u8(if template == 60 { 2 } else { 0 });
                    writer.write_i32(image.len() as i32);
                    writer.write_bytes(&image);
                    let _ = self.store_world_effect(&writer.into_message(-66).payload);
                }
            }
            if !self.world_effect_sprites.contains_key(&id) {
                self.missing_world_effects.insert(id);
            }
        }
        self.world_effect_sprites.get_mut(&id)
    }

    pub fn take_world_effect_request(&mut self, id: i16) -> bool {
        self.missing_world_effects.contains(&id) && self.requested_world_effects.insert(id)
    }
}

pub fn sync(state: &mut GameState, assets: &mut AssetStore, net: &mut NetworkSession) {
    crate::special_effects::sync(state, assets, net);
    for effect in &state.world_effects {
        if !state.world_effect_orders.contains_key(&effect.id) {
            if let Some(sprite) = assets.get_world_effect(effect.id) {
                state.world_effect_orders.insert(
                    effect.id,
                    sprite
                        .data
                        .frame_order
                        .iter()
                        .copied()
                        .filter_map(|frame| usize::try_from(frame).ok())
                        .collect(),
                );
            } else if assets.take_world_effect_request(effect.id) {
                let mut writer = MessageWriter::new();
                writer.write_i16(effect.id);
                net.send(writer.into_message(-66));
            }
        }
        if let Some(sequences) = assets.world_effect_status_orders.get(&effect.id) {
            state
                .world_effect_status_orders
                .entry(effect.id)
                .or_insert_with(|| sequences.clone());
        }
    }
}

pub fn handle_packet(
    state: &mut GameState,
    assets: &mut AssetStore,
    message: &Message,
) -> Result<(), ProtocolError> {
    let id = assets.store_world_effect(&message.payload)?;
    let sprite = &assets.world_effect_sprites[&id];
    state
        .world_effect_status_orders
        .insert(id, assets.world_effect_status_orders[&id].clone());
    state.world_effect_orders.insert(
        id,
        sprite
            .data
            .frame_order
            .iter()
            .copied()
            .filter_map(|frame| usize::try_from(frame).ok())
            .collect(),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::Path,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn root() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cuongbro-combat-effect-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    fn packet(id: i16, zoom: u8) -> Message {
        nro_services::encode_effect_template(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data"),
            zoom,
            id,
            id,
            231,
        )
        .unwrap()
    }

    #[test]
    fn original_native_effect_packets_decode_at_every_resource_zoom() {
        for zoom in 1..=4 {
            for id in [18, 23, 32, 33, 39, 41, 60] {
                let message = packet(id, zoom);
                let (decoded_id, sprite) = decode_packet(&message.payload, zoom)
                    .unwrap_or_else(|error| panic!("effect {id} x{zoom}: {error}"));
                assert_eq!(decoded_id, id);
                assert!(!sprite.data.frame_order.is_empty());
                assert!(!sprite.data.frames.is_empty());
                assert!(sprite.data.width > 0);
                assert!(sprite.data.height > 0);
            }
        }
    }

    #[test]
    fn accessory_native_status_markers_select_separate_rows_with_source_fallback() {
        for zoom in 1..=4 {
            let (_, sprite, rows) = decode_with_status(&packet(201, zoom).payload, zoom).unwrap();
            assert_eq!(rows.len(), 16);
            assert!(
                rows.iter().all(|row| !row.is_empty()
                    && row.iter().all(|frame| *frame < sprite.data.frames.len()))
            );
            assert!(rows.iter().any(|row| row != &rows[1]));
        }
    }

    #[test]
    fn effect_78_packet_keeps_optional_status_animation_tail_and_rejects_partial_tail() {
        let (_, sprite) = decode_packet(&packet(18, 2).payload, 2).unwrap();
        let mut payload = packet(18, 2).payload.to_vec();
        payload[..2].copy_from_slice(&78_i16.to_be_bytes());
        payload.extend([2, 2, 0, 0, 0, 1, 1, 0, 0]);
        let (_, _, rows) = decode_with_status(&payload, 2).unwrap();
        assert!(sprite.data.frames.len() > 1);
        assert_eq!(rows, [vec![0, 1], vec![0]]);
        payload.pop();
        assert!(decode_with_status(&payload, 2).is_err());
    }

    #[test]
    fn missing_effect_is_requested_once_then_loaded_from_the_packet_and_cache() {
        let root = root();
        let mut assets = AssetStore::standalone(2, &root);
        assets.configure_server("offline", 14445);
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.world_effects.push(WorldEffect::new(18, 10, 20, 1));
        let (mut net, messages) = NetworkSession::recording();
        sync(&mut state, &mut assets, &mut net);
        sync(&mut state, &mut assets, &mut net);
        let requests: Vec<_> = messages.try_iter().collect();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].command, -66);
        assert_eq!(requests[0].reader().read_i16().unwrap(), 18);
        handle_packet(&mut state, &mut assets, &packet(18, 2)).unwrap();
        assert!(!state.world_effect_orders[&18].is_empty());
        assert!(!assets.requested_world_effects.contains(&18));
        assets.world_effect_sprites.clear();
        assert!(assets.get_world_effect(18).is_some());
        assert!(assets.cache_dir.join("x2_effect_18").is_file());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn native_frame_order_and_loops_do_not_skip_the_first_frame() {
        let mut effect = WorldEffect::new(18, 10, 20, 2);
        let frames = [2, 0, 1, 1];
        for frame in frames.into_iter().cycle().take(8) {
            effect.update(&frames);
            assert_eq!(effect.frame, frame);
            assert!(!effect.done);
        }
        effect.update(&frames);
        assert!(effect.done);
    }

    #[test]
    fn native_effects_follow_effect_data_translation_not_character_translation() {
        let mut effect = WorldEffect::new(18, 100, 100, 1);
        assert_eq!(effect.paint_y(100, 12), 88);
        effect.actor_space = true;
        effect.offset_y = 39;
        assert_eq!(effect.paint_y(100, 12), 139);
    }

    #[test]
    fn truncated_or_negative_effect_payloads_fail_without_populating_the_cache() {
        let message = packet(18, 2);
        for length in [0, 1, 2, 5, 10, message.payload.len() - 1] {
            assert!(decode_packet(&message.payload[..length], 2).is_err());
        }
        let mut invalid = message.payload.to_vec();
        invalid[..2].copy_from_slice(&(-1_i16).to_be_bytes());
        assert!(decode_packet(&invalid, 2).is_err());
    }

    fn attached(action: u8, id: i16, layer: i8, loops: i8, count: i16) -> Message {
        let mut writer = MessageWriter::new();
        writer.write_u8(action);
        writer.write_i32(1);
        if action < 2 {
            writer.write_i16(id);
        }
        if action == 0 {
            writer.write_i8(layer);
            writer.write_i8(loops);
            writer.write_i16(count);
            writer.write_i8(0);
        }
        writer.into_message(-128)
    }

    #[test]
    fn attached_effects_replace_by_owner_and_id_and_remove_without_touching_global_effects() {
        let mut state = GameState::new("effect-test".into(), 14445);
        state.player.id = 1;
        state.world_effects.push(WorldEffect::new(18, 10, 20, 1));
        handle_attached(&mut state, &attached(0, 18, 0, -1, 1)).unwrap();
        handle_attached(&mut state, &attached(0, 18, 1, 2, 1)).unwrap();
        assert_eq!(state.world_effects.len(), 2);
        let effect = &state.world_effects[1];
        assert!(effect.attached && effect.stand_only);
        assert_eq!(effect.layer, Some(1));
        assert!(!effect.actor_space);
        handle_attached(&mut state, &attached(1, 18, 0, 0, 0)).unwrap();
        assert_eq!(state.world_effects.len(), 1);
        assert!(!state.world_effects[0].attached);
        handle_attached(&mut state, &attached(0, 20, 0, -1, 1)).unwrap();
        handle_attached(&mut state, &attached(0, 21, 0, -1, 1)).unwrap();
        handle_attached(&mut state, &attached(2, 0, 0, 0, 0)).unwrap();
        assert_eq!(state.world_effects.len(), 1);
    }

    #[test]
    fn packet_effect_loops_support_infinite_playback_and_source_inter_loop_waits() {
        let mut effect = WorldEffect::new(18, 0, 0, 1);
        effect.packet_options(0, -1, 2);
        for _ in 0..100 {
            effect.update(&[0, 1]);
        }
        assert!(!effect.done);
        effect.packet_options(1, 2, 3);
        effect.position = 0;
        effect.pause = 0;
        effect.update(&[0, 1]);
        effect.update(&[0, 1]);
        effect.update(&[0, 1]);
        assert_eq!(effect.frame, 1);
        effect.update(&[0, 1]);
        assert_eq!(effect.frame, 1);
        effect.update(&[0, 1]);
        assert_eq!(effect.frame, 0);
        effect.update(&[0, 1]);
        for _ in 0..3 {
            effect.update(&[0, 1]);
        }
        assert!(effect.done);
        assert_eq!(effect.paint_y(100, 12), 88);
    }

    #[test]
    fn positioned_effect_packets_keep_unsigned_id_layer_and_optional_legacy_count() {
        let mut state = GameState::new("effect-test".into(), 14445);
        let mut writer = MessageWriter::new();
        writer.write_i8(2);
        writer.write_i8(3);
        writer.write_u8(200);
        writer.write_i16(100);
        writer.write_i16(200);
        handle_positioned(&mut state, &writer.into_message(113)).unwrap();
        let effect = &state.world_effects[0];
        assert_eq!(
            (effect.id, effect.x, effect.y, effect.loops),
            (200, 100, 200, 1)
        );
        assert_eq!(effect.layer, Some(3));
    }

    #[test]
    fn truncated_attached_packets_preserve_existing_effects() {
        let packet = attached(0, 18, 0, -1, 1);
        let mut state = GameState::new("effect-test".into(), 14445);
        state.player.id = 1;
        for size in 0..packet.payload.len() {
            assert!(
                handle_attached(
                    &mut state,
                    &Message::new(-128, packet.payload[..size].to_vec())
                )
                .is_err()
            );
            assert!(state.world_effects.is_empty());
        }
    }
}
