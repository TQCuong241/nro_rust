use crate::player_packets::{equipped_flag_bag, equipped_player_parts};
use nro_data::GameCatalog;
use nro_domain::{PlayerId, PlayerSnapshot};
use nro_protocol::{Command, Message, MessageWriter, ProtocolError};

const PRIVATE_CHAT_DOMAIN_FRAGMENTS: &[&str] = &[
    ".com", ".net", ".online", ".vn", ".pw", ".pro", ".org", ".info", ".ml", ".ga", ".gq", ".cf",
    ".fun", ".xyz", ".io", ".club",
];
const PRIVATE_CHAT_BLOCKED_PHRASES: &[&str] = &[
    "\u{00F4}m cl",
    "m\u{1EB9} m\u{00E0}y",
    "nhu lon",
    "nhu cac",
    "\u{0111}\u{1EDD} m\u{1EDD}",
    "\u{0111}\u{1EDD} c\u{1EDD} m\u{1EDD}",
    "xi\u{00EA}n ch\u{1EBF}t",
    "giao ph\u{1ED1}i",
    "thi\u{1EC3}u n\u{0103}ng",
    "b\u{00FA} cu",
];
const PRIVATE_CHAT_BLOCKED_WORDS: &[&str] = &[
    "dkm",
    "\u{0111}km",
    "\u{0111}brr",
    "\u{0111}\u{1ECB}t",
    "\u{0111}\u{0129}",
    "\u{0111}\u{1EF9}",
    "cm",
    "cmm",
    "l\u{1ED3}n",
    "bu\u{1ED3}i",
    "cc",
    "c\u{1EB7}c",
    "\u{0111}\u{1EE5}",
    "fuck",
    "damn",
    "clmm",
    "dcmm",
    "cl",
    "tml",
    "dit",
    "dm",
    "db",
    "lol",
    "vc",
    "vl",
    "v\u{00E3}i",
    "\u{0111}\u{00E9}o",
    "dell",
    "m\u{1EB9}",
    "c\u{1EE9}t",
    "shit",
    "idiot",
    "kh\u{1ED1}n",
    "ng\u{00E1}o",
    "ch\u{00F3}",
    "dog",
    "\u{0111}cmm",
    "vcl",
    "vkl",
    "\u{0111}\u{1EF5}t",
    "dyt",
    "ngu",
    "\u{00F3}c",
];

pub fn encode_zone_chat(player_id: PlayerId, text: &str) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player_id.0));
    writer.write_utf(text)?;
    Ok(writer.into_message(Command::ZONE_CHAT.0))
}

pub fn encode_global_chat(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    text: &str,
) -> Result<Message, ProtocolError> {
    let (body, leg) = equipped_player_parts(catalog, player);
    let mut writer = MessageWriter::new();
    writer.write_utf(&player.name)?;
    writer.write_utf(&format!("|5|{}", normalize_global_chat_text(text)))?;
    writer.write_i32(java_i32(player.id.0));
    writer.write_i16(player.head);
    writer.write_i16(-1);
    writer.write_i16(body);
    writer.write_i16(equipped_flag_bag(catalog, player));
    writer.write_i16(leg);
    writer.write_i8(0);
    Ok(writer.into_message(Command::GLOBAL_CHAT_MESSAGE.0))
}

pub fn encode_private_chat(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    text: &str,
    client_version: u16,
) -> Result<Message, ProtocolError> {
    let (body, leg) = equipped_player_parts(catalog, player);
    let mut writer = MessageWriter::new();
    writer.write_utf(&player.name)?;
    writer.write_utf(&format!("|5|{text}"))?;
    writer.write_i32(java_i32(player.id.0));
    writer.write_i16(player.head);
    if client_version > 214 {
        writer.write_i16(-1);
    }
    writer.write_i16(body);
    writer.write_i16(equipped_flag_bag(catalog, player));
    writer.write_i16(leg);
    writer.write_i8(1);
    Ok(writer.into_message(Command::GLOBAL_CHAT_MESSAGE.0))
}

#[must_use]
pub fn private_chat_is_spam(player_name: &str, text: &str) -> bool {
    if player_name == "Ngojc" {
        return false;
    }
    let text = text.to_lowercase();
    PRIVATE_CHAT_DOMAIN_FRAGMENTS
        .iter()
        .chain(PRIVATE_CHAT_BLOCKED_PHRASES)
        .any(|fragment| text.contains(fragment))
        || text
            .split(|character: char| !character.is_alphanumeric())
            .any(|word| PRIVATE_CHAT_BLOCKED_WORDS.contains(&word))
}

#[must_use]
pub fn normalize_global_chat_text(text: &str) -> String {
    let text = text.chars().take(100).collect::<String>();
    [
        (".com", "***"),
        (".net", "***"),
        (".xyz", "***"),
        (".me", "***"),
        (".pro", "***"),
        (".mobi", "***"),
        (".online", "***"),
        (".info", "***"),
        (".tk", "***"),
        (".ml", "***"),
        (".ga", "***"),
        (".gq", "***"),
        (".io", "***"),
        (".club", "***"),
        ("cltx", "***"),
        ("cl", "***"),
        ("\u{0111}\u{1ECB}t", "***"),
        ("l\u{1ED3}n", "***"),
        ("sv admin", "admin dep trai"),
        ("sv l\u{00F9}a g\u{00E0}", "sv vip the"),
        ("l\u{00F9}a", "***"),
        ("l\u{00F9}a g\u{00E0}", "***"),
        ("server l\u{00F9}a g\u{00E0}", "server vip the"),
        ("c\u{1EB7}c", "***"),
    ]
    .into_iter()
    .fold(text, |filtered, (needle, replacement)| {
        filtered.replace(needle, replacement)
    })
}

fn java_i32(value: i64) -> i32 {
    let bytes = value.to_be_bytes();
    i32::from_be_bytes(bytes[4..].try_into().expect("four-byte slice"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{AccountId, Gender, ItemStack, ItemTemplateId};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    #[test]
    fn zone_chat_matches_java_command_44_payload() {
        let message = encode_zone_chat(PlayerId(45), "hello").unwrap();
        assert_eq!(message.command, 44);
        let mut reader = message.reader();
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_utf().unwrap(), "hello");
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn global_chat_matches_java_command_92_payload_and_filtering() {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "speaker".to_owned(),
                gender: Gender::Earth,
                head: 5,
            })
            .unwrap();
        let player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
        let message =
            encode_global_chat(&GameCatalog::default(), &player, "visit test.com").unwrap();
        assert_eq!(message.command, 92);
        let mut reader = message.reader();
        assert_eq!(reader.read_utf().unwrap(), "speaker");
        assert_eq!(reader.read_utf().unwrap(), "|5|visit test***");
        assert_eq!(reader.read_i32().unwrap(), java_i32(player.id.0));
        assert_eq!(reader.read_i16().unwrap(), 5);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), 57);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), 58);
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.remaining(), 0);
        assert_eq!(normalize_global_chat_text(&"x".repeat(101)).len(), 100);
    }

    #[test]
    fn private_chat_matches_java_packet_92_version_branch_and_spam_policy() {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(2),
                name: "speaker".to_owned(),
                gender: Gender::Earth,
                head: 5,
            })
            .unwrap();
        let player = repository.load_by_account(AccountId(2)).unwrap().unwrap();

        let legacy = encode_private_chat(&GameCatalog::default(), &player, "hello", 214).unwrap();
        let mut reader = legacy.reader();
        assert_eq!(legacy.command, 92);
        assert_eq!(reader.read_utf().unwrap(), "speaker");
        assert_eq!(reader.read_utf().unwrap(), "|5|hello");
        assert_eq!(reader.read_i32().unwrap(), java_i32(player.id.0));
        assert_eq!(reader.read_i16().unwrap(), 5);
        assert_eq!(reader.read_i16().unwrap(), 57);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), 58);
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.remaining(), 0);

        let modern = encode_private_chat(&GameCatalog::default(), &player, "hello", 215).unwrap();
        let mut reader = modern.reader();
        reader.read_utf().unwrap();
        reader.read_utf().unwrap();
        reader.read_i32().unwrap();
        assert_eq!(reader.read_i16().unwrap(), 5);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), 57);

        assert!(private_chat_is_spam("speaker", "visit test.com"));
        assert!(private_chat_is_spam("speaker", "FUCK"));
        assert!(!private_chat_is_spam("speaker", "hello friend"));
        assert!(!private_chat_is_spam("Ngojc", "visit test.com"));
    }

    #[test]
    fn chat_uses_equipped_flag_bag_part() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(3),
                name: "speaker".to_owned(),
                gender: Gender::Earth,
                head: 5,
            })
            .unwrap();
        let mut player = repository.load_by_account(AccountId(3)).unwrap().unwrap();
        player.equipment.push(ItemStack {
            slot: 8,
            template_id: ItemTemplateId(78),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        });

        let message = encode_global_chat(&catalog, &player, "hello").unwrap();
        let mut reader = message.reader();
        reader.read_utf().unwrap();
        reader.read_utf().unwrap();
        reader.read_i32().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        assert_eq!(reader.read_i16().unwrap(), 736);
    }
}
