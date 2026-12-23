use nro_network::CipherState;
use nro_protocol::{Command, Message, MessageReader, MessageWriter, ProtocolError};

pub const CLIENT_VERSION: &str = "2.3.7";
pub const CLIENT_BUILD_VERSION: &str = "v24";
pub const CLIENT_TYPE_PC: i8 = 4;
pub const DEFAULT_ZOOM_LEVEL: u8 = 2;
pub const WIDE_CAPABILITIES: &str = "|stats64|economy64|options16|hdicons|bossradar|autocrystalmenu|bosstimers|bossicons";
pub const MAX_SERVER_PAYLOAD: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HandshakeInfo {
    pub key: Vec<u8>,
    pub secondary_host: Option<String>,
    pub secondary_port: Option<i32>,
    pub connect_secondary: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ClientFrameStream {
    cipher: Option<CipherState>,
    key: Vec<u8>,
    buffer: Vec<u8>,
    head: usize,
}

impl ClientFrameStream {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub const fn has_key(&self) -> bool {
        self.cipher.is_some()
    }

    pub fn set_key(&mut self, key: &[u8]) -> Result<(), String> {
        self.cipher = Some(CipherState::new(key).map_err(|err| err.to_string())?);
        self.key = key.to_vec();
        Ok(())
    }

    pub fn encode_outgoing_into(
        &mut self,
        message: &Message,
        wire: &mut Vec<u8>,
    ) -> Result<(), String> {
        let size = u16::try_from(message.payload.len())
            .map_err(|_| format!("client payload too large: {}", message.payload.len()))?;
        wire.reserve(message.payload.len() + 3);
        let cmd_byte = message.command.to_be_bytes()[0];
        let size_bytes = size.to_be_bytes();
        if let Some(cipher) = &mut self.cipher {
            wire.push(cipher.encrypt_write(cmd_byte));
            wire.push(cipher.encrypt_write(size_bytes[0]));
            wire.push(cipher.encrypt_write(size_bytes[1]));
            let start = wire.len();
            wire.extend_from_slice(&message.payload);
            cipher.encrypt_slice(&mut wire[start..]);
        } else {
            wire.push(cmd_byte);
            wire.extend_from_slice(&size_bytes);
            wire.extend_from_slice(&message.payload);
        }
        Ok(())
    }

    pub fn encode_outgoing(&mut self, message: &Message) -> Result<Vec<u8>, String> {
        let mut wire = Vec::with_capacity(message.payload.len() + 3);
        self.encode_outgoing_into(message, &mut wire)?;
        Ok(wire)
    }

    pub fn push_incoming_bytes(&mut self, bytes: &[u8]) {
        if self.head == self.buffer.len() {
            self.buffer.clear();
            self.head = 0;
        }
        self.buffer.extend_from_slice(bytes);
    }

    fn consume(&mut self, count: usize) {
        self.head += count;
        if self.head >= self.buffer.len() {
            self.buffer.clear();
            self.head = 0;
            if self.buffer.capacity() > 262_144 {
                self.buffer.shrink_to(65_536);
            }
        } else if self.head >= 4096 && self.head * 2 >= self.buffer.len() {
            let remaining = self.buffer.len() - self.head;
            self.buffer.copy_within(self.head.., 0);
            self.buffer.truncate(remaining);
            self.head = 0;
        }
    }

    pub fn next_message(&mut self) -> Result<Option<Message>, String> {
        let slice = &self.buffer[self.head..];
        if slice.is_empty() {
            return Ok(None);
        }
        let Some(cipher) = &mut self.cipher else {
            if slice.len() < 3 {
                return Ok(None);
            }
            let command = i8::from_be_bytes([slice[0]]);
            let size = usize::from(u16::from_be_bytes([slice[1], slice[2]]));
            if size > MAX_SERVER_PAYLOAD {
                return Err(format!("plain payload exceeds max: {size}"));
            }
            if slice.len() < 3 + size {
                return Ok(None);
            }
            let payload = slice[3..3 + size].to_vec();
            self.consume(3 + size);
            return Ok(Some(Message::new(command, payload)));
        };

        // Allocation-free header peek using `cipher.read_cursor()` + stored session key.
        let key_len = self.key.len();
        let read_cursor = cipher.read_cursor();
        let peek = |offset: usize, byte: u8| byte ^ self.key[(read_cursor + offset) % key_len];

        let command = i8::from_be_bytes([peek(0, slice[0])]);
        let is_extended = is_extended_server_command(command);
        let header_len = if is_extended { 4 } else { 3 };
        if slice.len() < header_len {
            return Ok(None);
        }
        let size = if is_extended {
            let low = usize::from(peek(1, slice[1]).wrapping_add(128));
            let mid = usize::from(peek(2, slice[2]).wrapping_add(128));
            let high = usize::from(peek(3, slice[3]).wrapping_add(128));
            low | (mid << 8) | (high << 16)
        } else {
            usize::from(u16::from_be_bytes([peek(1, slice[1]), peek(2, slice[2])]))
        };
        if size > MAX_SERVER_PAYLOAD {
            return Err(format!(
                "encrypted payload exceeds max: {size} (cmd {command})"
            ));
        }
        if slice.len() < header_len + size {
            return Ok(None);
        }

        // Advance read cursor past header bytes, then decrypt payload in one slice pass.
        for &byte in &slice[..header_len] {
            let _ = cipher.decrypt_read(byte);
        }
        let mut payload = slice[header_len..header_len + size].to_vec();
        cipher.decrypt_slice(&mut payload);
        self.consume(header_len + size);
        Ok(Some(Message::new(command, payload)))
    }
}

#[must_use]
pub const fn is_extended_server_command(command: i8) -> bool {
    matches!(
        Command(command).server_frame_length(),
        nro_protocol::FrameLength::Extended24
    )
}

pub fn decode_handshake_key(message: &Message) -> Result<HandshakeInfo, ProtocolError> {
    let mut reader = message.reader();
    let len = usize::from(reader.read_u8()?);
    let mut key = Vec::with_capacity(len);
    for _ in 0..len {
        key.push(reader.read_u8()?);
    }
    for idx in 0..key.len().saturating_sub(1) {
        key[idx + 1] ^= key[idx];
    }
    let secondary_host = (reader.remaining() >= 2)
        .then(|| reader.read_utf())
        .transpose()?;
    let secondary_port = if secondary_host.is_some() && reader.remaining() >= 4 {
        Some(reader.read_i32()?)
    } else {
        None
    };
    let connect_secondary = if secondary_port.is_some() && reader.remaining() >= 1 {
        reader.read_u8()? != 0
    } else {
        false
    };
    Ok(HandshakeInfo {
        key,
        secondary_host,
        secondary_port,
        connect_secondary,
    })
}

pub fn read_option_id(reader: &mut MessageReader<'_>) -> Result<u16, ProtocolError> {
    let id = reader.read_u8()?;
    if id == 255 {
        reader.read_u16()
    } else {
        Ok(u16::from(id))
    }
}

#[must_use]
pub fn build_handshake_request() -> Message {
    Message::new(Command::HANDSHAKE.0, Vec::new())
}

pub fn build_client_type(
    width: i32,
    height: i32,
    zoom_level: u8,
) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_i8(2);
    writer.write_i8(CLIENT_TYPE_PC);
    writer.write_u8(zoom_level);
    writer.write_bool(false);
    writer.write_i32(width / i32::from(zoom_level.max(1)));
    writer.write_i32(height / i32::from(zoom_level.max(1)));
    writer.write_bool(true);
    writer.write_bool(true);
    writer.write_utf(&format!("desktop|{CLIENT_VERSION}{WIDE_CAPABILITIES}"))?;
    Ok(writer.into_message(Command::LOGIN.0))
}

pub fn build_login(
    username: &str,
    password: &str,
    login_type: i8,
) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_utf(username)?;
    writer.write_utf(password)?;
    writer.write_utf(CLIENT_VERSION)?;
    writer.write_i8(login_type);
    Ok(writer.into_message(Command::LOGIN.0))
}

pub fn build_guest_login(username: &str) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_utf(username)?;
    writer.write_i8(1);
    Ok(writer.into_message(Command::LOGIN_2.0))
}

pub fn build_registration(fields: &[String; 9]) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    for value in fields {
        writer.write_utf(value)?;
    }
    Ok(writer.into_message(42))
}

pub fn build_create_character(name: &str, gender: i8, hair: i8) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_i8(2);
    writer.write_utf(name)?;
    writer.write_i8(gender);
    writer.write_i8(hair);
    Ok(writer.into_message(Command::CREATE_CHARACTER.0))
}

#[must_use]
pub fn build_update_data() -> Message {
    Message::new(-87, Vec::new())
}

#[must_use]
pub fn build_update_map() -> Message {
    Message::new(Command::CREATE_CHARACTER.0, vec![6])
}

#[must_use]
pub fn build_update_skill() -> Message {
    Message::new(Command::CREATE_CHARACTER.0, vec![7])
}

#[must_use]
pub fn build_update_item() -> Message {
    Message::new(Command::CREATE_CHARACTER.0, vec![8])
}

#[must_use]
pub fn build_request_map_template(map_id: u8) -> Message {
    Message::new(Command::CREATE_CHARACTER.0, vec![10, map_id])
}

#[must_use]
pub fn build_client_ok() -> Message {
    Message::new(Command::CREATE_CHARACTER.0, vec![13])
}

#[must_use]
pub fn build_finish_update() -> Message {
    Message::new(Command::FINISH_UPDATE.0, Vec::new())
}

#[must_use]
pub fn build_finish_load_map() -> Message {
    Message::new(Command::FINISH_LOAD_MAP.0, Vec::new())
}

#[must_use]
pub fn build_request_icon(icon_id: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(icon_id);
    writer.into_message(-67)
}

/// Exact port of `Service.updateCaption(sbyte gender)` (`Service.cs:687-695`, cmd `-41`).
#[must_use]
pub fn build_update_caption(gender: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(gender);
    writer.into_message(-41)
}

pub fn build_request_frame_image(name: &str) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_utf(name)?;
    Ok(writer.into_message(66))
}

#[must_use]
pub fn build_skill_not_focus(action: u8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(action);
    writer.into_message(-45)
}

#[must_use]
pub fn build_skill_not_focus_with_template(action: u8, template: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(action);
    writer.write_i16(template);
    writer.into_message(-45)
}

#[must_use]
pub fn build_new_skill(
    template: u8,
    x: i16,
    y: i16,
    dir: i8,
    target_x: i16,
    target_y: i16,
) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(20);
    writer.write_u8(template);
    writer.write_i16(x);
    writer.write_i16(y);
    writer.write_i8(dir);
    writer.write_i16(target_x);
    writer.write_i16(target_y);
    writer.into_message(-45)
}

#[must_use]
pub fn build_request_bg_template(bg_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(bg_id);
    writer.into_message(-32)
}

#[must_use]
pub fn build_request_mob_template(mob_id: u8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(mob_id);
    writer.into_message(11)
}

#[must_use]
pub fn build_magic_tree(action: u8) -> Message {
    Message::new(-34, vec![action])
}

#[must_use]
pub fn build_complete_transport() -> Message {
    Message::new(-105, Vec::new())
}

#[must_use]
pub fn build_move(x: i16, y: i16, in_air: bool, send_y: bool) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(i8::from(in_air));
    writer.write_i16(x);
    if send_y {
        writer.write_i16(y);
    }
    writer.into_message(Command::MOVE.0)
}

pub fn build_zone_chat(text: &str) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_utf(text)?;
    Ok(writer.into_message(Command::ZONE_CHAT.0))
}

#[must_use]
pub fn build_select_skill(skill_template_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(skill_template_id);
    writer.into_message(Command::SELECT_SKILL.0)
}

#[must_use]
pub fn build_attack_mob(mob_index: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(mob_index);
    writer.into_message(Command::ATTACK_MOB.0)
}

#[must_use]
pub fn build_attack_player(player_id: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(player_id);
    writer.into_message(Command::ATTACK_PLAYER.0)
}

#[must_use]
pub fn build_pick_item(item_map_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(item_map_id);
    writer.into_message(-20)
}

#[must_use]
pub fn build_change_map_waypoint() -> Message {
    Message::new(Command::CHANGE_MAP.0, Vec::new())
}

#[must_use]
pub fn build_get_map_offline() -> Message {
    Message::new(-33, Vec::new())
}

#[must_use]
pub fn build_resource_request(action: u8) -> Message {
    Message::new(-74, vec![action])
}

#[must_use]
pub fn build_open_zone_list() -> Message {
    Message::new(29, Vec::new())
}

#[must_use]
pub fn build_change_zone(zone_id: i8) -> Message {
    Message::new(Command::CHANGE_ZONE.0, vec![zone_id.to_be_bytes()[0]])
}

#[must_use]
pub fn build_open_npc(npc_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(npc_id);
    writer.into_message(Command::OPEN_NPC_MENU.0)
}

#[must_use]
pub fn build_confirm_npc(npc_id: i16, select_index: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(npc_id);
    writer.write_i8(select_index);
    writer.into_message(Command::CONFIRM_NPC_MENU.0)
}

#[must_use]
pub fn build_use_bag_item(slot: i8) -> Message {
    build_item_action(0, 1, slot)
}

#[must_use]
pub fn build_drop_bag_item(slot: i8) -> Message {
    build_item_action(2, 1, slot)
}

#[must_use]
pub fn build_item_action(action: i8, container: i8, slot: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(action);
    writer.write_i8(container);
    writer.write_i8(slot);
    writer.into_message(Command::ITEM_ACTION.0)
}

#[must_use]
pub fn build_transfer_item(transfer_type: i8, slot: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(transfer_type);
    writer.write_i8(slot);
    writer.into_message(Command::USE_ITEM.0)
}

#[must_use]
pub fn build_buy_shop_item(purchase_type: i8, template_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(purchase_type);
    writer.write_i16(template_id);
    writer.into_message(6)
}

#[must_use]
pub fn build_increase_point(stat_type: i8, points: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(16);
    writer.write_i8(stat_type);
    writer.write_i16(points);
    writer.into_message(-30)
}

#[must_use]
pub fn build_increase_pet_point(stat_type: i8, points: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(18);
    writer.write_i8(stat_type);
    writer.write_i16(points);
    writer.into_message(-30)
}

#[must_use]
pub fn build_sale_item(action: i8, item_type: i8, slot: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(action);
    writer.write_i8(item_type);
    writer.write_i16(slot);
    writer.into_message(7)
}

#[must_use]
pub fn build_revive() -> Message {
    Message::new(-16, Vec::new())
}

#[must_use]
pub fn build_return_home() -> Message {
    Message::new(Command::RETURN_HOME.0, Vec::new())
}

#[must_use]
pub fn build_choose_capsule_map(index: i8) -> Message {
    Message::new(-91, vec![index.to_be_bytes()[0]])
}

#[must_use]
pub fn build_pet_info() -> Message {
    Message::new(Command::PET_INFO.0, Vec::new())
}

#[must_use]
pub fn build_pet_status(status: i8) -> Message {
    Message::new(Command::PET_STATUS.0, vec![status.to_be_bytes()[0]])
}

#[must_use]
pub fn build_open_intrinsic_menu() -> Message {
    Message::new(112, vec![0])
}

#[must_use]
pub fn build_save_skill_shortcuts(values: [i8; crate::state::SKILL_SHORTCUT_COUNT]) -> Message {
    Message::new(-113, values.map(|value| value.to_be_bytes()[0]).to_vec())
}

#[must_use]
pub fn build_detailed_stats(for_pet: bool) -> Message {
    Message::new(111, vec![u8::from(for_pet)])
}

#[must_use]
pub fn build_request_clan(clan_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(clan_id);
    writer.into_message(-53)
}

pub fn build_search_clan(query: &str) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_utf(query)?;
    Ok(writer.into_message(-47))
}

#[must_use]
pub fn build_clan_member_list(clan_id: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(clan_id);
    writer.into_message(-50)
}

pub fn build_clan_chat(text: &str) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_utf(text)?;
    Ok(writer.into_message(-51))
}

#[must_use]
pub fn build_clan_ask_pea() -> Message {
    Message::new(-51, vec![1])
}

#[must_use]
pub fn build_clan_ask_join(clan_id: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(2);
    writer.write_i32(clan_id);
    writer.into_message(-51)
}

#[must_use]
pub fn build_clan_donate(message_id: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(message_id);
    writer.into_message(-54)
}

#[must_use]
pub fn build_clan_join_decision(message_id: i32, action: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(message_id);
    writer.write_i8(action);
    writer.into_message(-49)
}

#[must_use]
pub fn build_clan_leave() -> Message {
    Message::new(-55, Vec::new())
}

#[must_use]
pub fn build_clan_invite(action: i8, player_id: i32, clan_id: i32, code: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(action);
    if action == 0 {
        writer.write_i32(player_id);
    } else if action == 1 || action == 2 {
        writer.write_i32(clan_id);
        writer.write_i32(code);
    }
    writer.into_message(-57)
}

#[must_use]
pub fn build_clan_remote(member_id: i32, role: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(member_id);
    writer.write_i8(role);
    writer.into_message(-56)
}

/// Port of `Service.getClan` (`Service.cs:663-676`, cmd `-46`).
pub fn build_get_clan_flags(action: i8, flag_id: i8, text: &str) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_i8(action);
    if action == 2 || action == 4 {
        writer.write_i8(flag_id);
        writer.write_utf(text)?;
    }
    Ok(writer.into_message(-46))
}

/// Request clan flag icon IDs (`-62`), matching `Service.cs:412` (`getFlagImage`).
#[must_use]
pub fn build_request_clan_image(img_id: u8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(img_id);
    writer.into_message(-62)
}

#[must_use]
pub fn build_request_bag_image(bag: u8) -> Message {
    Message::new(-63, vec![bag])
}

/// Consignment requests (`-100`) matching `nro-services::decode_consignment_request`.
#[must_use]
pub fn build_consignment_list(slot: i16, money_type: i8, price: i64, quantity: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_i16(slot);
    writer.write_i8(money_type);
    writer.write_i64(price);
    writer.write_i32(quantity);
    writer.into_message(-100)
}

#[must_use]
pub fn build_consignment_claim(action: i8, listing_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(action);
    writer.write_i16(listing_id);
    writer.into_message(-100)
}

#[must_use]
pub fn build_consignment_buy(listing_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(3);
    writer.write_i16(listing_id);
    writer.into_message(-100)
}

#[must_use]
pub fn build_consignment_page(tab: i8, page: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(4);
    writer.write_i8(tab);
    writer.write_i8(page);
    writer.into_message(-100)
}

#[must_use]
pub fn build_consignment_bump(listing_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(5);
    writer.write_i16(listing_id);
    writer.into_message(-100)
}

/// Radar collection requests (`127`) matching `nro-services::radar::decode_request`.
#[must_use]
pub fn build_radar_open() -> Message {
    Message::new(127, vec![0])
}

#[must_use]
pub fn build_radar_toggle(card_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_i16(card_id);
    writer.into_message(127)
}

/// Server-driven typed input form submission (`-125`) matching `nro-services::decode_typed_input`.
pub fn build_typed_input(values: &[String]) -> Result<Message, ProtocolError> {
    let count = u8::try_from(values.len())
        .map_err(|_| ProtocolError::InvalidFrame("typed input field count overflow"))?;
    let mut writer = MessageWriter::new();
    writer.write_u8(count);
    for value in values {
        writer.write_utf(value)?;
    }
    Ok(writer.into_message(-125))
}

/// Combine / upgrade request (`-81`) matching `nro-services::decode_combine_request`.
#[must_use]
pub fn build_combine(action: i8, item_indices: &[i8]) -> Message {
    let count = item_indices.len().min(usize::from(i8::MAX as u8));
    let mut writer = MessageWriter::with_capacity(2 + count);
    writer.write_i8(action);
    writer.write_i8(count as i8);
    for &slot in &item_indices[..count] {
        writer.write_i8(slot);
    }
    writer.into_message(-81)
}

/// Combat PK flag requests (`-103`) matching `nro-services::decode_combat_flag_request`.
#[must_use]
pub fn build_combat_flag_menu() -> Message {
    Message::new(-103, vec![0])
}

#[must_use]
pub fn build_choose_combat_flag(flag: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(1);
    writer.write_i8(flag);
    writer.into_message(-103)
}

/// Target player menu request (`-79`) matching `nro-services::ClientRequest::PlayerMenu`.
#[must_use]
pub fn build_player_menu(player_id: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(player_id);
    writer.into_message(-79)
}

/// Global chat (`-71`) and private chat (`-72`) requests.
pub fn build_global_chat(text: &str) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_utf(text)?;
    Ok(writer.into_message(Command::GLOBAL_CHAT_REQUEST.0))
}

pub fn build_private_chat(player_id: i32, text: &str) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_i32(player_id);
    writer.write_utf(text)?;
    Ok(writer.into_message(Command::PRIVATE_CHAT_REQUEST.0))
}

/// Port of `Service.giaodich` (`Service.cs:204-225`, cmd `-86`).
#[must_use]
pub fn build_trade(action: i8, player_id: i32, index: i8, amount: i64) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(action);
    if action == 0 || action == 1 {
        writer.write_i32(player_id);
    } else if action == 2 {
        writer.write_i8(index);
        writer.write_i64(amount);
    }
    writer.into_message(-86)
}

/// Port of `Service.friend` (`Service.cs:345-358`, cmd `-80`).
#[must_use]
pub fn build_friend(action: i8, player_id: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(action);
    if player_id != -1 {
        writer.write_i32(player_id);
    }
    writer.into_message(-80)
}

/// Port of `Service.enemy` (`Service.cs:2882-2895`, cmd `-99`).
#[must_use]
pub fn build_enemy(action: i8, char_id: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(action);
    if action == 1 || action == 2 {
        writer.write_i32(char_id);
    }
    writer.into_message(-99)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_network::{FrameCodec, encode_key_payload};

    #[test]
    fn shortcut_save_uses_the_native_command_and_ten_signed_template_bytes() {
        let values = [2, -1, 9, -1, -1, -1, -1, -1, -1, 24];
        let packet = build_save_skill_shortcuts(values);
        assert_eq!(packet.command, -113);
        assert_eq!(
            packet.payload,
            vec![2, 255, 9, 255, 255, 255, 255, 255, 255, 24]
        );
    }

    #[test]
    fn intrinsic_menu_uses_original_service_command_and_action() {
        let packet = build_open_intrinsic_menu();
        assert_eq!(packet.command, 112);
        assert_eq!(packet.payload, vec![0]);
    }

    #[test]
    fn decodes_golden_key_and_matches_nro_network_codec() {
        let key = b"NguyenDucVuEntertainment";
        let payload = encode_key_payload(key).unwrap();
        let msg = Message::new(Command::HANDSHAKE.0, payload);
        let decoded = decode_handshake_key(&msg).unwrap();
        assert_eq!(decoded.key, key);

        let mut stream = ClientFrameStream::new();
        stream.set_key(&decoded.key).unwrap();
        let login = build_login("test", "1234", 0).unwrap();
        let client_wire = stream.encode_outgoing(&login).unwrap();

        let mut server_cipher = CipherState::new(key).unwrap();
        let codec = FrameCodec::new(65_535);
        let (server_decoded, used) = codec
            .decode_standard_encrypted(&client_wire, &mut server_cipher)
            .unwrap();
        assert_eq!(used, client_wire.len());
        assert_eq!(server_decoded.command, Command::LOGIN.0);

        let extended = Message::new(-87, vec![42; 70_000]);
        let server_wire = FrameCodec::new(100_000)
            .encode_server_encrypted(&extended, &mut server_cipher)
            .unwrap();
        stream.push_incoming_bytes(&server_wire[..100]);
        assert!(stream.next_message().unwrap().is_none());
        stream.push_incoming_bytes(&server_wire[100..]);
        let received = stream.next_message().unwrap().unwrap();
        assert_eq!(received.command, -87);
        assert_eq!(received.payload.len(), 70_000);
    }

    #[test]
    fn account_and_guest_login_match_original_service_field_order() {
        let packet = build_login("testuser", "testpass", 0).unwrap();
        assert_eq!(packet.command, -29);
        let mut reader = packet.reader();
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.read_utf().unwrap(), "testuser");
        assert_eq!(reader.read_utf().unwrap(), "testpass");
        assert_eq!(reader.read_utf().unwrap(), CLIENT_VERSION);
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.remaining(), 0);
        let guest = build_guest_login("").unwrap();
        assert_eq!(guest.command, -101);
        let mut reader = guest.reader();
        assert_eq!(reader.read_utf().unwrap(), "");
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn client_profile_uses_csharp_logical_size_qwerty_and_touch_flags() {
        let packet = build_client_type(1024, 600, 2).unwrap();
        let mut reader = packet.reader();
        assert_eq!(reader.read_i8().unwrap(), 2);
        assert_eq!(reader.read_i8().unwrap(), CLIENT_TYPE_PC);
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert!(!reader.read_bool().unwrap());
        assert_eq!(reader.read_i32().unwrap(), 512);
        assert_eq!(reader.read_i32().unwrap(), 300);
        assert!(reader.read_bool().unwrap());
        assert!(reader.read_bool().unwrap());
        assert_eq!(
            reader.read_utf().unwrap(),
            format!("desktop|{CLIENT_VERSION}{WIDE_CAPABILITIES}")
        );
    }

    #[test]
    fn registration_writes_all_nine_fields_with_credentials_last() {
        let fields = [
            "02",
            "11",
            "2000",
            "Test address",
            "123456789",
            "01/01/2020",
            "Test place",
            "testuser",
            "testpass",
        ]
        .map(str::to_owned);
        let packet = build_registration(&fields).unwrap();
        assert_eq!(packet.command, 42);
        let mut reader = packet.reader();
        for expected in fields {
            assert_eq!(reader.read_utf().unwrap(), expected);
        }
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn character_creation_uses_original_head_ids_not_hair_indices() {
        for gender in 0..3 {
            for hair in 0..3 {
                let head = crate::login::HAIR_IDS[gender][hair];
                let packet = build_create_character("testname", gender as i8, head).unwrap();
                assert_eq!(packet.command, -28);
                let mut reader = packet.reader();
                assert_eq!(reader.read_i8().unwrap(), 2);
                assert_eq!(reader.read_utf().unwrap(), "testname");
                assert_eq!(reader.read_i8().unwrap(), gender as i8);
                assert_eq!(reader.read_i8().unwrap(), head);
                assert_eq!(reader.remaining(), 0);
            }
        }
    }

    #[test]
    fn frame_stream_decodes_cmd12_as_extended_and_compacts_cursor() {
        let key = b"TestHandshakeKey1234";
        let mut server_cipher = CipherState::new(key).unwrap();
        let mut stream = ClientFrameStream::new();
        stream.set_key(key).unwrap();

        // Command 12 uses 3-byte extended length framing in server_frame_length().
        let payload = vec![0xAB; 512];
        let msg = Message::new(12, payload.clone());
        let wire = FrameCodec::new(65_535)
            .encode_server_encrypted(&msg, &mut server_cipher)
            .unwrap();

        // Feed in small chunks to exercise zero-clone peek and cursor advancement.
        for chunk in wire.chunks(17) {
            stream.push_incoming_bytes(chunk);
        }
        let decoded = stream
            .next_message()
            .unwrap()
            .expect("cmd 12 frame should decode");
        assert_eq!(decoded.command, 12);
        assert_eq!(decoded.payload, payload);
        assert!(stream.next_message().unwrap().is_none());
    }
}
