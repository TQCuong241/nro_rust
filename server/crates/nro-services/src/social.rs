use crate::{
    ServiceError, player_packets::equipped_flag_bag, player_packets::player_appearance_parts,
};
use nro_data::GameCatalog;
use nro_domain::{PlayerId, PlayerSnapshot, SocialContact};
use nro_protocol::{Message, MessageReader, MessageWriter, ProtocolError};
use std::fmt;

pub const FRIEND_COMMAND: i8 = -80;
pub const ENEMY_COMMAND: i8 = -99;
pub const MAX_SOCIAL_CONTACTS: usize = u8::MAX as usize;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FriendRequest {
    OpenList,
    MakeFriend { target_id: PlayerId },
    RemoveFriend { target_id: PlayerId },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnemyRequest {
    OpenList,
    Revenge { target_id: PlayerId },
    RemoveEnemy { target_id: PlayerId },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SocialMutationError {
    InvalidPlayer,
    InvalidTargetId,
    SelfTarget,
    TargetOffline,
    TargetMismatch,
    InvalidTarget,
    DuplicateFriend,
    FriendNotFound,
    DuplicateEnemy,
    EnemyNotFound,
    ListFull,
}

impl fmt::Display for SocialMutationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self {
            Self::InvalidPlayer => "Dữ liệu nhân vật không hợp lệ",
            Self::InvalidTargetId => "Mã người chơi được chọn không hợp lệ",
            Self::SelfTarget => "Bạn không thể chọn chính mình",
            Self::TargetOffline => "Người chơi được chọn đang ngoại tuyến",
            Self::TargetMismatch => "Người chơi tìm được không khớp với lựa chọn",
            Self::InvalidTarget => "Dữ liệu người chơi được chọn không hợp lệ",
            Self::DuplicateFriend => "Người chơi đã có trong danh sách bạn bè",
            Self::FriendNotFound => "Người chơi không có trong danh sách bạn bè",
            Self::DuplicateEnemy => "Người chơi đã có trong danh sách kẻ thù",
            Self::EnemyNotFound => "Người chơi không có trong danh sách kẻ thù",
            Self::ListFull => "Danh sách liên hệ đã đầy",
        };
        formatter.write_str(reason)
    }
}

impl std::error::Error for SocialMutationError {}

pub(crate) fn decode_friend_request(
    reader: &mut MessageReader<'_>,
) -> Result<Option<FriendRequest>, ProtocolError> {
    let request = match reader.read_i8()? {
        0 => FriendRequest::OpenList,
        1 => FriendRequest::MakeFriend {
            target_id: PlayerId(i64::from(reader.read_i32()?)),
        },
        2 => FriendRequest::RemoveFriend {
            target_id: PlayerId(i64::from(reader.read_i32()?)),
        },
        _ => return Ok(None),
    };
    require_empty_payload(reader, "friend request has trailing payload")?;
    Ok(Some(request))
}

pub(crate) fn decode_enemy_request(
    reader: &mut MessageReader<'_>,
) -> Result<Option<EnemyRequest>, ProtocolError> {
    let request = match reader.read_i8()? {
        0 => EnemyRequest::OpenList,
        1 => EnemyRequest::Revenge {
            target_id: PlayerId(i64::from(reader.read_i32()?)),
        },
        2 => EnemyRequest::RemoveEnemy {
            target_id: PlayerId(i64::from(reader.read_i32()?)),
        },
        _ => return Ok(None),
    };
    require_empty_payload(reader, "enemy request has trailing payload")?;
    Ok(Some(request))
}

fn require_empty_payload(
    reader: &MessageReader<'_>,
    reason: &'static str,
) -> Result<(), ProtocolError> {
    if reader.remaining() == 0 {
        Ok(())
    } else {
        Err(ProtocolError::InvalidFrame(reason))
    }
}

/// Validate Java's initial "make friend" request without mutating the player.
/// The confirmation handler must call [`accept_friend`] and revalidate again,
/// because the target can disconnect or the list can change while the menu is open.
pub fn validate_make_friend(
    player: &PlayerSnapshot,
    target_id: PlayerId,
    online_target: Option<&PlayerSnapshot>,
) -> Result<(), SocialMutationError> {
    checked_friend_target(player, target_id, online_target).map(|_| ())
}

/// Accept a confirmed friend request. The caller's snapshot is replaced only
/// after every validation succeeds, so rejected requests cannot partially mutate it.
pub fn accept_friend(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    target_id: PlayerId,
    online_target: Option<&PlayerSnapshot>,
) -> Result<SocialContact, SocialMutationError> {
    let target = checked_friend_target(player, target_id, online_target)?;
    let contact = social_contact_from_player(catalog, target)?;
    let mut updated = player.clone();
    updated.friends.push(contact.clone());
    validate_snapshot(&updated)?;
    *player = updated;
    Ok(contact)
}

/// Remove one friend by id, committing only after the request is fully valid.
pub fn remove_friend(
    player: &mut PlayerSnapshot,
    target_id: PlayerId,
) -> Result<SocialContact, SocialMutationError> {
    validate_actor_and_id(player, target_id)?;
    let index = player
        .friends
        .iter()
        .position(|contact| contact.id == target_id)
        .ok_or(SocialMutationError::FriendNotFound)?;
    let mut updated = player.clone();
    let removed = updated.friends.remove(index);
    validate_snapshot(&updated)?;
    *player = updated;
    Ok(removed)
}

/// Add the online attacker to the enemy list after a valid player death.
/// This implements the intended duplicate-by-target check; the Java expression
/// `ene.id == ene.id` is a legacy typo and must not be reproduced.
pub fn add_enemy(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    target_id: PlayerId,
    online_target: Option<&PlayerSnapshot>,
) -> Result<SocialContact, SocialMutationError> {
    let target = checked_enemy_target(player, target_id, online_target)?;
    let contact = social_contact_from_player(catalog, target)?;
    let mut updated = player.clone();
    updated.enemies.push(contact.clone());
    validate_snapshot(&updated)?;
    *player = updated;
    Ok(contact)
}

/// Remove one enemy by id, committing only after the request is fully valid.
pub fn remove_enemy(
    player: &mut PlayerSnapshot,
    target_id: PlayerId,
) -> Result<SocialContact, SocialMutationError> {
    validate_actor_and_id(player, target_id)?;
    let index = player
        .enemies
        .iter()
        .position(|contact| contact.id == target_id)
        .ok_or(SocialMutationError::EnemyNotFound)?;
    let mut updated = player.clone();
    let removed = updated.enemies.remove(index);
    validate_snapshot(&updated)?;
    *player = updated;
    Ok(removed)
}

/// Validate the command -99 revenge target before opening the confirmation menu.
pub fn validate_revenge(
    player: &PlayerSnapshot,
    target_id: PlayerId,
    online_target: Option<&PlayerSnapshot>,
) -> Result<(), SocialMutationError> {
    validate_actor_and_id(player, target_id)?;
    if !player.enemies.iter().any(|contact| contact.id == target_id) {
        return Err(SocialMutationError::EnemyNotFound);
    }
    checked_online_target(target_id, online_target).map(|_| ())
}

/// Build the cached Java friend/enemy record for an online player.
pub fn social_contact_from_player(
    catalog: &GameCatalog,
    target: &PlayerSnapshot,
) -> Result<SocialContact, SocialMutationError> {
    validate_target_id(target.id)?;
    target
        .validate()
        .map_err(|_| SocialMutationError::InvalidTarget)?;
    let (head, body, leg) = player_appearance_parts(catalog, target);
    Ok(SocialContact {
        id: target.id,
        name: target.name.clone(),
        head,
        body,
        leg,
        bag: java_i8_from_i16(equipped_flag_bag(catalog, target)),
        power: target.power,
    })
}

/// Encode Java command -80 action 0. `resolve_online` may return a freshly
/// derived contact to refresh appearance and power; the persisted name remains
/// authoritative, matching the legacy server.
pub fn encode_friend_list(
    player: &PlayerSnapshot,
    mut resolve_online: impl FnMut(PlayerId) -> Option<SocialContact>,
) -> Result<Message, ServiceError> {
    let count = social_count(player.friends.len())?;
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_u8(count);
    for contact in &player.friends {
        let live = checked_live_contact(contact, resolve_online(contact.id))?;
        let displayed = live.as_ref().unwrap_or(contact);
        writer.write_i32(wire_player_id(contact.id)?);
        writer.write_i16(displayed.head);
        writer.write_i16(-1);
        writer.write_i16(displayed.body);
        writer.write_i16(displayed.leg);
        writer.write_i8(displayed.bag);
        writer.write_utf(&contact.name)?;
        writer.write_bool(live.is_some());
        writer.write_utf(&format_social_power(displayed.power))?;
    }
    Ok(writer.into_message(FRIEND_COMMAND))
}

/// Encode Java command -99 action 0. Enemy packets intentionally write the bag
/// as a short and put the formatted power before the online flag.
pub fn encode_enemy_list(
    player: &PlayerSnapshot,
    mut resolve_online: impl FnMut(PlayerId) -> Option<SocialContact>,
) -> Result<Message, ServiceError> {
    let count = social_count(player.enemies.len())?;
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_u8(count);
    for contact in &player.enemies {
        let live = checked_live_contact(contact, resolve_online(contact.id))?;
        let displayed = live.as_ref().unwrap_or(contact);
        writer.write_i32(wire_player_id(contact.id)?);
        writer.write_i16(displayed.head);
        writer.write_i16(-1);
        writer.write_i16(displayed.body);
        writer.write_i16(displayed.leg);
        writer.write_i16(i16::from(displayed.bag));
        writer.write_utf(&contact.name)?;
        writer.write_utf(&format_social_power(displayed.power))?;
        writer.write_bool(live.is_some());
    }
    Ok(writer.into_message(ENEMY_COMMAND))
}

/// Encode Java command -80 action 2 after a successful friend removal.
pub fn encode_friend_removed(target_id: PlayerId) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_i8(2);
    writer.write_i32(wire_player_id(target_id)?);
    Ok(writer.into_message(FRIEND_COMMAND))
}

/// Java uses command -99 action -1 to dismiss the revenge wait dialog.
#[must_use]
pub fn encode_enemy_wait_closed() -> Message {
    Message::new(ENEMY_COMMAND, vec![u8::MAX])
}

/// Java `Util.numberToMoney`, with Vietnamese grouping and at most two decimals.
#[must_use]
pub fn format_social_power(power: i64) -> String {
    let (divisor, suffix) = if power >= 1_000_000_000 {
        (1_000_000_000_u64, " Tỷ")
    } else if power >= 1_000_000 {
        (1_000_000_u64, " Tr")
    } else if power >= 1_000 {
        (1_000_u64, " k")
    } else {
        return format_grouped_integer(power);
    };
    let (whole, hundredths) = rounded_hundredths(power.unsigned_abs(), divisor);
    let mut formatted = group_unsigned(whole);
    if hundredths != 0 {
        formatted.push(',');
        if hundredths.is_multiple_of(10) {
            formatted.push(char::from(b'0' + hundredths / 10));
        } else {
            formatted.push(char::from(b'0' + hundredths / 10));
            formatted.push(char::from(b'0' + hundredths % 10));
        }
    }
    formatted.push_str(suffix);
    formatted
}

fn checked_friend_target<'a>(
    player: &PlayerSnapshot,
    target_id: PlayerId,
    online_target: Option<&'a PlayerSnapshot>,
) -> Result<&'a PlayerSnapshot, SocialMutationError> {
    validate_actor_and_id(player, target_id)?;
    if player.friends.iter().any(|contact| contact.id == target_id) {
        return Err(SocialMutationError::DuplicateFriend);
    }
    if player.friends.len() >= MAX_SOCIAL_CONTACTS {
        return Err(SocialMutationError::ListFull);
    }
    checked_online_target(target_id, online_target)
}

fn checked_enemy_target<'a>(
    player: &PlayerSnapshot,
    target_id: PlayerId,
    online_target: Option<&'a PlayerSnapshot>,
) -> Result<&'a PlayerSnapshot, SocialMutationError> {
    validate_actor_and_id(player, target_id)?;
    if player.enemies.iter().any(|contact| contact.id == target_id) {
        return Err(SocialMutationError::DuplicateEnemy);
    }
    if player.enemies.len() >= MAX_SOCIAL_CONTACTS {
        return Err(SocialMutationError::ListFull);
    }
    checked_online_target(target_id, online_target)
}

fn validate_actor_and_id(
    player: &PlayerSnapshot,
    target_id: PlayerId,
) -> Result<(), SocialMutationError> {
    validate_snapshot(player)?;
    validate_target_id(target_id)?;
    if player.id == target_id {
        return Err(SocialMutationError::SelfTarget);
    }
    Ok(())
}

fn validate_snapshot(player: &PlayerSnapshot) -> Result<(), SocialMutationError> {
    player
        .validate()
        .map_err(|_| SocialMutationError::InvalidPlayer)
}

fn validate_target_id(target_id: PlayerId) -> Result<(), SocialMutationError> {
    i32::try_from(target_id.0)
        .ok()
        .filter(|id| *id > 0)
        .map(|_| ())
        .ok_or(SocialMutationError::InvalidTargetId)
}

fn checked_online_target(
    target_id: PlayerId,
    online_target: Option<&PlayerSnapshot>,
) -> Result<&PlayerSnapshot, SocialMutationError> {
    let target = online_target.ok_or(SocialMutationError::TargetOffline)?;
    if target.id != target_id {
        return Err(SocialMutationError::TargetMismatch);
    }
    target
        .validate()
        .map_err(|_| SocialMutationError::InvalidTarget)?;
    Ok(target)
}

fn checked_live_contact(
    persisted: &SocialContact,
    live: Option<SocialContact>,
) -> Result<Option<SocialContact>, ServiceError> {
    if live
        .as_ref()
        .is_some_and(|contact| contact.id != persisted.id)
    {
        return Err(ServiceError::InvalidState(
            "social resolver returned a mismatched player",
        ));
    }
    Ok(live)
}

fn social_count(count: usize) -> Result<u8, ServiceError> {
    u8::try_from(count).map_err(|_| ServiceError::InvalidState("social list exceeds byte capacity"))
}

fn wire_player_id(player_id: PlayerId) -> Result<i32, ServiceError> {
    i32::try_from(player_id.0)
        .ok()
        .filter(|id| *id > 0)
        .ok_or(ServiceError::InvalidState(
            "social contact id is outside Java int range",
        ))
}

fn java_i8_from_i16(value: i16) -> i8 {
    i8::from_be_bytes([value.to_be_bytes()[1]])
}

fn rounded_hundredths(value: u64, divisor: u64) -> (u64, u8) {
    let mut whole = value / divisor;
    let scaled_remainder = (value % divisor) * 100;
    let mut hundredths = scaled_remainder / divisor;
    let rounding_remainder = scaled_remainder % divisor;
    let round_up = rounding_remainder > divisor / 2
        || (rounding_remainder == divisor / 2 && !hundredths.is_multiple_of(2));
    if round_up {
        hundredths += 1;
    }
    if hundredths == 100 {
        whole += 1;
        hundredths = 0;
    }
    (
        whole,
        u8::try_from(hundredths).expect("rounded hundredths must fit u8"),
    )
}

fn format_grouped_integer(value: i64) -> String {
    if value.is_negative() {
        format!("-{}", group_unsigned(value.unsigned_abs()))
    } else {
        group_unsigned(value.unsigned_abs())
    }
}

fn group_unsigned(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, character) in digits.chars().enumerate() {
        if index != 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(character);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{AccountId, Gender};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn players() -> (PlayerSnapshot, PlayerSnapshot) {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "alpha1".to_owned(),
                gender: Gender::Earth,
                head: 1,
            })
            .unwrap();
        repository
            .create(&NewPlayer {
                account_id: AccountId(2),
                name: "bravo2".to_owned(),
                gender: Gender::Namek,
                head: 2,
            })
            .unwrap();
        let first = repository.load_by_account(AccountId(1)).unwrap().unwrap();
        let second = repository.load_by_account(AccountId(2)).unwrap().unwrap();
        (first, second)
    }

    fn contact(id: i64, name: &str, seed: i16, power: i64) -> SocialContact {
        SocialContact {
            id: PlayerId(id),
            name: name.to_owned(),
            head: seed,
            body: seed + 1,
            leg: seed + 2,
            bag: i8::try_from(seed).unwrap(),
            power,
        }
    }

    #[test]
    fn friend_packet_matches_java_layout_and_refreshes_online_fields() {
        let (mut player, _) = players();
        player.friends = vec![
            contact(2, "cached_name", 10, 1_000),
            contact(3, "offline", 20, 2_000),
        ];
        let live = contact(2, "renamed_online", 30, 1_234_567);
        let message = encode_friend_list(&player, |id| (id == live.id).then(|| live.clone()))
            .expect("friend list should encode");

        assert_eq!(message.command, FRIEND_COMMAND);
        let mut reader = message.reader();
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_i32().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 30);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), 31);
        assert_eq!(reader.read_i16().unwrap(), 32);
        assert_eq!(reader.read_i8().unwrap(), 30);
        assert_eq!(reader.read_utf().unwrap(), "cached_name");
        assert!(reader.read_bool().unwrap());
        assert_eq!(reader.read_utf().unwrap(), "1,23 Tr");

        assert_eq!(reader.read_i32().unwrap(), 3);
        assert_eq!(reader.read_i16().unwrap(), 20);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), 21);
        assert_eq!(reader.read_i16().unwrap(), 22);
        assert_eq!(reader.read_i8().unwrap(), 20);
        assert_eq!(reader.read_utf().unwrap(), "offline");
        assert!(!reader.read_bool().unwrap());
        assert_eq!(reader.read_utf().unwrap(), "2 k");
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn enemy_packet_uses_short_bag_and_power_before_online_flag() {
        let (mut player, _) = players();
        player.enemies = vec![SocialContact {
            bag: -1,
            ..contact(2, "enemy", 40, 9_876)
        }];
        let message = encode_enemy_list(&player, |_| None).expect("enemy list should encode");

        assert_eq!(message.command, ENEMY_COMMAND);
        let mut reader = message.reader();
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i32().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 40);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), 41);
        assert_eq!(reader.read_i16().unwrap(), 42);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_utf().unwrap(), "enemy");
        assert_eq!(reader.read_utf().unwrap(), "9,88 k");
        assert!(!reader.read_bool().unwrap());
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn removal_and_wait_packets_match_java_actions() {
        assert_eq!(
            encode_friend_removed(PlayerId(0x0102_0304))
                .unwrap()
                .payload
                .as_ref(),
            &[2, 1, 2, 3, 4]
        );
        assert_eq!(encode_enemy_wait_closed().payload.as_ref(), &[u8::MAX]);
    }

    #[test]
    fn invalid_friend_requests_never_mutate_the_snapshot() {
        let (mut player, target) = players();
        let catalog = GameCatalog::default();

        let before = player.clone();
        assert_eq!(
            accept_friend(&catalog, &mut player, PlayerId(0), Some(&target)),
            Err(SocialMutationError::InvalidTargetId)
        );
        assert_eq!(player, before);

        let own_snapshot = player.clone();
        assert_eq!(
            accept_friend(&catalog, &mut player, own_snapshot.id, Some(&own_snapshot)),
            Err(SocialMutationError::SelfTarget)
        );
        assert_eq!(player, before);

        assert_eq!(
            accept_friend(&catalog, &mut player, target.id, None),
            Err(SocialMutationError::TargetOffline)
        );
        assert_eq!(player, before);

        assert_eq!(
            accept_friend(&catalog, &mut player, PlayerId(3), Some(&target)),
            Err(SocialMutationError::TargetMismatch)
        );
        assert_eq!(player, before);

        player.friends.push(contact(target.id.0, "existing", 1, 1));
        let duplicate_state = player.clone();
        assert_eq!(
            accept_friend(&catalog, &mut player, target.id, Some(&target)),
            Err(SocialMutationError::DuplicateFriend)
        );
        assert_eq!(player, duplicate_state);

        assert_eq!(
            remove_friend(&mut player, PlayerId(99)),
            Err(SocialMutationError::FriendNotFound)
        );
        assert_eq!(player, duplicate_state);
    }

    #[test]
    fn invalid_enemy_and_revenge_requests_never_mutate_the_snapshot() {
        let (mut player, target) = players();
        let catalog = GameCatalog::default();
        let before = player.clone();

        assert_eq!(
            add_enemy(&catalog, &mut player, target.id, None),
            Err(SocialMutationError::TargetOffline)
        );
        assert_eq!(player, before);
        assert_eq!(
            validate_revenge(&player, target.id, Some(&target)),
            Err(SocialMutationError::EnemyNotFound)
        );
        assert_eq!(player, before);

        player.enemies.push(contact(target.id.0, "existing", 1, 1));
        let duplicate_state = player.clone();
        assert_eq!(
            add_enemy(&catalog, &mut player, target.id, Some(&target)),
            Err(SocialMutationError::DuplicateEnemy)
        );
        assert_eq!(player, duplicate_state);
        assert_eq!(
            validate_revenge(&player, target.id, None),
            Err(SocialMutationError::TargetOffline)
        );
        assert_eq!(player, duplicate_state);
        assert_eq!(
            remove_enemy(&mut player, PlayerId(99)),
            Err(SocialMutationError::EnemyNotFound)
        );
        assert_eq!(player, duplicate_state);
    }

    #[test]
    fn valid_social_mutations_cache_target_and_commit_atomically() {
        let (mut player, mut target) = players();
        target.power = 987_654;
        let catalog = GameCatalog::default();

        let friend = accept_friend(&catalog, &mut player, target.id, Some(&target)).unwrap();
        assert_eq!(friend.id, target.id);
        assert_eq!(friend.name, target.name);
        assert_eq!(friend.power, target.power);
        assert_eq!(player.friends, vec![friend.clone()]);
        assert_eq!(remove_friend(&mut player, target.id).unwrap(), friend);
        assert!(player.friends.is_empty());

        let enemy = add_enemy(&catalog, &mut player, target.id, Some(&target)).unwrap();
        assert_eq!(player.enemies, vec![enemy.clone()]);
        assert!(validate_revenge(&player, target.id, Some(&target)).is_ok());
        assert_eq!(remove_enemy(&mut player, target.id).unwrap(), enemy);
        assert!(player.enemies.is_empty());
    }

    #[test]
    fn power_format_matches_vietnamese_java_examples() {
        assert_eq!(format_social_power(-1_234), "-1.234");
        assert_eq!(format_social_power(999), "999");
        assert_eq!(format_social_power(1_000), "1 k");
        assert_eq!(format_social_power(12_340), "12,34 k");
        assert_eq!(format_social_power(1_234_567), "1,23 Tr");
        assert_eq!(format_social_power(1_999_999), "2 Tr");
        assert_eq!(format_social_power(1_234_000_000), "1,23 Tỷ");
    }
}
