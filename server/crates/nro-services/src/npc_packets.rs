use nro_domain::{MabuEggState, NpcTemplateId};
use nro_protocol::{Command, Message, MessageWriter, ProtocolError};

const MABU_EGG_NPC_ID: i16 = 50;
const MABU_EGG_IMAGE_ID: i16 = 4_664;

pub fn encode_npc_menu<'a>(
    npc_id: NpcTemplateId,
    title: &str,
    option_labels: impl IntoIterator<Item = &'a str>,
) -> Result<Message, ProtocolError> {
    let option_labels = option_labels.into_iter().collect::<Vec<_>>();
    let option_count = u8::try_from(option_labels.len())
        .map_err(|_| ProtocolError::InvalidFrame("NPC menu has more than 255 options"))?;
    let mut writer = MessageWriter::new();
    writer.write_i16(npc_id.0);
    writer.write_utf(title)?;
    writer.write_u8(option_count);
    for label in option_labels {
        writer.write_utf(label)?;
    }
    Ok(writer.into_message(Command::CONFIRM_NPC_MENU.0))
}

pub fn encode_open_tab_combine(
    info_text: &str,
    top_text: &str,
    npc_id: NpcTemplateId,
) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(0); // OPEN_TAB_COMBINE = 0
    writer.write_utf(info_text)?;
    writer.write_utf(top_text)?;
    writer.write_i16(npc_id.0);
    Ok(writer.into_message(-81))
}

pub fn encode_combine_info(item_indices: &[i8]) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_i8(1);
    writer.write_i8(i8::try_from(item_indices.len()).unwrap_or(0));
    for &index in item_indices {
        writer.write_i8(index);
    }
    Ok(writer.into_message(-81))
}

#[must_use]
pub fn encode_combine_success() -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(2);
    writer.into_message(-81)
}

#[must_use]
pub fn encode_combine_fail() -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(3);
    writer.into_message(-81)
}

#[must_use]
pub fn encode_mabu_egg_status(egg: MabuEggState, now_ms: u64) -> Message {
    let remaining_seconds = egg
        .created_at_ms
        .saturating_add(egg.incubation_ms)
        .saturating_sub(now_ms)
        / 1_000;
    let remaining_seconds = i32::try_from(remaining_seconds).unwrap_or(i32::MAX);
    let mut writer = MessageWriter::new();
    writer.write_i16(MABU_EGG_NPC_ID);
    writer.write_u8(1);
    writer.write_i16(MABU_EGG_IMAGE_ID);
    writer.write_u8(0);
    writer.write_i32(remaining_seconds);
    writer.into_message(-122)
}

#[must_use]
pub fn encode_mabu_egg_removed() -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(101);
    writer.into_message(-117)
}

#[must_use]
pub fn encode_mabu_battle_points(points: i16, maximum: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer
        .write_utf("TL")
        .expect("fixed Mabư point label is valid UTF");
    writer.write_i16(points);
    writer.write_i16(maximum.max(1));
    writer.write_i16(3);
    writer.into_message(-115)
}

#[must_use]
pub fn encode_mabu_battle_percent(percent: i16, maximum: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer
        .write_utf("%")
        .expect("fixed Mabư percent label is valid UTF");
    writer.write_i16(percent);
    writer.write_i16(maximum.max(1));
    writer.write_i16(3);
    writer.into_message(-115)
}

pub const TUTORIAL_NPC_CON_MEO: NpcTemplateId = NpcTemplateId(5);

pub fn encode_tutorial(
    npc_id: NpcTemplateId,
    text: &str,
    avatar: Option<i16>,
) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_i16(npc_id.0);
    writer.write_utf(text)?;
    if let Some(avatar_id) = avatar.filter(|&id| id != -1) {
        writer.write_i16(avatar_id);
    }
    Ok(writer.into_message(38))
}

#[must_use]
pub fn encode_hide_wait_dialog() -> Message {
    Message::new(-99, vec![u8::MAX])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npc_menu_matches_the_java_command_32_payload() {
        let message = encode_npc_menu(
            NpcTemplateId(11),
            "Where do you want to go?",
            ["Earth", "Saiyan", "Supermarket"],
        )
        .unwrap();
        assert_eq!(message.command, 32);

        let mut reader = message.reader();
        assert_eq!(reader.read_i16().unwrap(), 11);
        assert_eq!(reader.read_utf().unwrap(), "Where do you want to go?");
        assert_eq!(reader.read_u8().unwrap(), 3);
        assert_eq!(reader.read_utf().unwrap(), "Earth");
        assert_eq!(reader.read_utf().unwrap(), "Saiyan");
        assert_eq!(reader.read_utf().unwrap(), "Supermarket");
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn mabu_egg_packets_match_java_payloads() {
        let status = encode_mabu_egg_status(
            MabuEggState {
                created_at_ms: 1_000,
                incubation_ms: 86_400_000,
            },
            2_000,
        );
        assert_eq!(status.command, -122);
        let mut reader = status.reader();
        assert_eq!(reader.read_i16().unwrap(), 50);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i16().unwrap(), 4_664);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i32().unwrap(), 86_399);
        assert_eq!(reader.remaining(), 0);

        let ready = encode_mabu_egg_status(
            MabuEggState {
                created_at_ms: 1_000,
                incubation_ms: 1_000,
            },
            3_000,
        );
        let mut reader = ready.reader();
        reader.read_i16().unwrap();
        reader.read_u8().unwrap();
        reader.read_i16().unwrap();
        reader.read_u8().unwrap();
        assert_eq!(reader.read_i32().unwrap(), 0);

        let removed = encode_mabu_egg_removed();
        assert_eq!(removed.command, -117);
        let mut reader = removed.reader();
        assert_eq!(reader.read_u8().unwrap(), 101);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn mabu_battle_progress_packets_match_java_payloads() {
        let points = encode_mabu_battle_points(7, 10);
        assert_eq!(points.command, -115);
        let mut reader = points.reader();
        assert_eq!(reader.read_utf().unwrap(), "TL");
        assert_eq!(reader.read_i16().unwrap(), 7);
        assert_eq!(reader.read_i16().unwrap(), 10);
        assert_eq!(reader.read_i16().unwrap(), 3);
        assert_eq!(reader.remaining(), 0);

        let percent = encode_mabu_battle_percent(12, 20);
        let mut reader = percent.reader();
        assert_eq!(reader.read_utf().unwrap(), "%");
        assert_eq!(reader.read_i16().unwrap(), 12);
        assert_eq!(reader.read_i16().unwrap(), 20);
        assert_eq!(reader.read_i16().unwrap(), 3);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn tutorial_matches_the_java_command_38_payload() {
        let without_avatar = encode_tutorial(
            TUTORIAL_NPC_CON_MEO,
            "Bạn chuyển khu quá nhanh, vui lòng chờ một chút.",
            None,
        )
        .unwrap();
        assert_eq!(without_avatar.command, 38);
        let mut reader = without_avatar.reader();
        assert_eq!(reader.read_i16().unwrap(), 5);
        assert_eq!(
            reader.read_utf().unwrap(),
            "Bạn chuyển khu quá nhanh, vui lòng chờ một chút."
        );
        assert_eq!(reader.remaining(), 0);

        let with_avatar = encode_tutorial(TUTORIAL_NPC_CON_MEO, "Hello", Some(123)).unwrap();
        assert_eq!(with_avatar.command, 38);
        let mut reader = with_avatar.reader();
        assert_eq!(reader.read_i16().unwrap(), 5);
        assert_eq!(reader.read_utf().unwrap(), "Hello");
        assert_eq!(reader.read_i16().unwrap(), 123);
        assert_eq!(reader.remaining(), 0);

        let hide_wait = encode_hide_wait_dialog();
        assert_eq!(hide_wait.command, -99);
        assert_eq!(hide_wait.payload.as_ref(), &[u8::MAX]);
    }
}
