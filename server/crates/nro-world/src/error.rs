use crate::model::ZoneKey;
use nro_domain::{
    CombatError, ItemTemplateId, MapId, MobTemplateId, PetStatus, PlayerId, SkillTemplateId,
};
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorldError {
    DuplicateZone,
    ZoneNotFound,
    NoAvailableZone(MapId),
    ZoneFull(ZoneKey),
    PlayerNotFound,
    PetNotFound(PlayerId),
    PetUnavailable,
    CompanionNotFound(PlayerId),
    CompanionUnavailable,
    PetGoingHome(PlayerId),
    PetStatusUnsupported(PetStatus),
    AlreadyPresent,
    AlreadyInWorld,
    BossAlreadyRegistered(i32),
    BossAlreadyActive(i32),
    BossNotFound(i32),
    BossDead(i32),
    BossDefinitionInvalid(&'static str),
    BossWaitingTurn,
    BossMapMismatch {
        boss_id: i32,
        expected: MapId,
        actual: MapId,
    },
    MobTemplateNotFound(MobTemplateId),
    InvalidMobOverride,
    MobNotFound(i16),
    MobDead(i16),
    MobStunned(i16),
    MapItemNotFound(i16),
    MapItemOwnedByAnotherPlayer(i32),
    MapItemUnpickable(i32),
    SatelliteLimitReached(ZoneKey),
    InvalidSatelliteTemplate(ItemTemplateId),
    UnknownItemTemplate(ItemTemplateId),
    InvalidItemQuantity,
    PlayerDead(PlayerId),
    SkillNotSelected,
    SkillCharging,
    SkillNotLearned(SkillTemplateId),
    SkillCannotAttack {
        template_id: SkillTemplateId,
        skill_type: i8,
    },
    SkillRequiresSpecialHandling(SkillTemplateId),
    CannotAttackSelf,
    CannotAttackOwnPet,
    TargetNotInZone,
    TargetOutOfRange,
    PlayerTargetNotAllowed(PlayerId),
    InvalidPkType(i8),
    InvalidFlag(i8),
    ReviveProtection,
    CombatDisabled,
    PlayerStunned,
    InvalidStamina,
    StaminaExhausted,
    ArithmeticOverflow,
    Combat(CombatError),
    InvalidCatalog(&'static str),
    QueueClosed,
    QueueFull,
    CommandCancelled,
    ResponseTimeout,
    WorkerPanicked,
}

impl fmt::Display for WorldError {
    #[allow(clippy::too_many_lines)]
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateZone => formatter.write_str("Khu vực đã tồn tại"),
            Self::ZoneNotFound => formatter.write_str("Không tìm thấy khu vực"),
            Self::NoAvailableZone(map_id) => {
                write!(formatter, "Bản đồ {map_id} không còn khu trống")
            }
            Self::ZoneFull(zone) => write!(
                formatter,
                "Khu {} của bản đồ {} đã đầy",
                zone.zone_id, zone.map_id
            ),
            Self::PlayerNotFound => formatter.write_str("Không tìm thấy người chơi"),
            Self::PetNotFound(master_id) => {
                write!(formatter, "Không tìm thấy đệ tử của người chơi {master_id}")
            }
            Self::PetUnavailable => formatter.write_str("Đệ tử hiện không khả dụng"),
            Self::CompanionNotFound(master_id) => {
                write!(
                    formatter,
                    "Không tìm thấy thú cưng của người chơi {master_id}"
                )
            }
            Self::CompanionUnavailable => formatter.write_str("Thú cưng hiện không khả dụng"),
            Self::PetGoingHome(master_id) => {
                write!(formatter, "Đệ tử của người chơi {master_id} đang về nhà")
            }
            Self::PetStatusUnsupported(status) => {
                write!(
                    formatter,
                    "Trạng thái đệ tử {} không cho phép xuất hiện trên bản đồ",
                    match status {
                        PetStatus::Follow => "đi theo",
                        PetStatus::Protect => "bảo vệ",
                        PetStatus::Attack => "tấn công",
                        PetStatus::GoHome => "về nhà",
                        PetStatus::Fusion => "hợp thể",
                        PetStatus::Htvv => "hợp thể vĩnh viễn",
                    }
                )
            }
            Self::AlreadyPresent => formatter.write_str("Người chơi đã có mặt trong khu vực"),
            Self::AlreadyInWorld => formatter.write_str("Người chơi đã có mặt trong trò chơi"),
            Self::BossAlreadyRegistered(id) => write!(formatter, "Boss {id} đã được đăng ký"),
            Self::BossAlreadyActive(id) => write!(formatter, "Boss {id} đã xuất hiện"),
            Self::BossNotFound(id) => write!(formatter, "Không tìm thấy boss {id}"),
            Self::BossDead(id) => write!(formatter, "Boss {id} đã bị hạ"),
            Self::BossDefinitionInvalid(reason) => {
                write!(formatter, "Dữ liệu boss không hợp lệ: {reason}")
            }
            Self::BossWaitingTurn => formatter.write_str("Boss đang chờ đến lượt chiến đấu"),
            Self::BossMapMismatch {
                boss_id,
                expected,
                actual,
            } => write!(
                formatter,
                "Boss {boss_id} phải ở bản đồ {expected}, nhưng đang ở bản đồ {actual}"
            ),
            Self::MobTemplateNotFound(template_id) => {
                write!(formatter, "Không tìm thấy quái {template_id} trong bản đồ")
            }
            Self::InvalidMobOverride => formatter.write_str("Cấu hình quái tùy chỉnh không hợp lệ"),
            Self::MobNotFound(index) => write!(formatter, "Không tìm thấy quái {index}"),
            Self::MobDead(index) => write!(formatter, "Quái {index} đã bị hạ"),
            Self::MobStunned(index) => write!(formatter, "Quái {index} đang bị choáng hoặc mù"),
            Self::MapItemNotFound(item_id) => {
                write!(formatter, "Không tìm thấy vật phẩm {item_id} trên bản đồ")
            }
            Self::MapItemOwnedByAnotherPlayer(item_id) => {
                write!(formatter, "Vật phẩm {item_id} thuộc về người chơi khác")
            }
            Self::MapItemUnpickable(item_id) => {
                write!(formatter, "Không thể nhặt vật phẩm {item_id}")
            }
            Self::SatelliteLimitReached(zone) => {
                write!(
                    formatter,
                    "Khu {} của bản đồ {} đã có 3 vệ tinh",
                    zone.zone_id, zone.map_id
                )
            }
            Self::InvalidSatelliteTemplate(template_id) => {
                write!(
                    formatter,
                    "Vật phẩm {template_id} không phải vệ tinh được hỗ trợ"
                )
            }
            Self::UnknownItemTemplate(template_id) => {
                write!(formatter, "Không tìm thấy dữ liệu vật phẩm {template_id}")
            }
            Self::InvalidItemQuantity => {
                formatter.write_str("Số lượng vật phẩm trên bản đồ không hợp lệ")
            }
            Self::PlayerDead(player_id) => write!(formatter, "Người chơi {player_id} đã bị hạ"),
            Self::SkillNotSelected => formatter.write_str("Bạn chưa chọn kỹ năng"),
            Self::SkillCharging => formatter.write_str("Kỹ năng đang tụ lực"),
            Self::SkillNotLearned(template_id) => {
                write!(formatter, "Bạn chưa học kỹ năng {template_id}")
            }
            Self::SkillCannotAttack {
                template_id,
                skill_type,
            } => write!(
                formatter,
                "Kỹ năng {template_id} loại {skill_type} không thể dùng để tấn công trực tiếp"
            ),
            Self::SkillRequiresSpecialHandling(template_id) => write!(
                formatter,
                "Kỹ năng {template_id} cần cách xử lý tấn công riêng"
            ),
            Self::CannotAttackSelf => formatter.write_str("Bạn không thể tấn công chính mình"),
            Self::CannotAttackOwnPet => {
                formatter.write_str("Bạn không thể tấn công đệ tử của mình")
            }
            Self::TargetNotInZone => formatter.write_str("Mục tiêu không ở cùng khu vực"),
            Self::TargetOutOfRange => formatter.write_str("Mục tiêu nằm ngoài tầm tấn công"),
            Self::PlayerTargetNotAllowed(player_id) => {
                write!(formatter, "Không thể tấn công người chơi {player_id}")
            }
            Self::InvalidPkType(pk_type) => write!(formatter, "Chế độ PK không hợp lệ: {pk_type}"),
            Self::InvalidFlag(flag) => write!(formatter, "Cờ chiến đấu không hợp lệ: {flag}"),
            Self::ReviveProtection => {
                formatter.write_str("Đang trong thời gian bảo vệ sau hồi sinh")
            }
            Self::CombatDisabled => formatter.write_str("Chức năng chiến đấu đang tạm tắt"),
            Self::PlayerStunned => formatter.write_str("Bạn đang bị choáng hoặc mù"),
            Self::InvalidStamina => formatter.write_str("Dữ liệu thể lực không hợp lệ"),
            Self::StaminaExhausted => formatter.write_str("Bạn đã hết thể lực"),
            Self::ArithmeticOverflow => {
                formatter.write_str("Giá trị trong trò chơi vượt quá giới hạn cho phép")
            }
            Self::Combat(error) => error.fmt(formatter),
            Self::InvalidCatalog(reason) => {
                write!(formatter, "Dữ liệu bản đồ không hợp lệ: {reason}")
            }
            Self::QueueClosed => formatter.write_str("Hệ thống xử lý trò chơi đang đóng"),
            Self::QueueFull => formatter.write_str("Hệ thống xử lý trò chơi đang quá tải"),
            Self::CommandCancelled => {
                formatter.write_str("Thao tác trong trò chơi đã bị hủy hoặc hết hạn")
            }
            Self::ResponseTimeout => {
                formatter.write_str("Hệ thống phản hồi quá lâu, vui lòng thử lại")
            }
            Self::WorkerPanicked => formatter.write_str("Hệ thống xử lý trò chơi gặp lỗi"),
        }
    }
}

impl std::error::Error for WorldError {}

impl From<CombatError> for WorldError {
    fn from(error: CombatError) -> Self {
        Self::Combat(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::ZoneId;

    #[test]
    fn vietnamese_world_zone_errors_do_not_expose_debug_fields() {
        let zone = ZoneKey {
            map_id: MapId(154),
            zone_id: ZoneId(3),
        };
        assert_eq!(
            WorldError::ZoneFull(zone).to_string(),
            "Khu 3 của bản đồ 154 đã đầy"
        );
        assert_eq!(
            WorldError::SatelliteLimitReached(zone).to_string(),
            "Khu 3 của bản đồ 154 đã có 3 vệ tinh"
        );
    }

    #[test]
    fn vietnamese_world_pet_status_and_combat_errors() {
        assert_eq!(
            WorldError::PetStatusUnsupported(PetStatus::Fusion).to_string(),
            "Trạng thái đệ tử hợp thể không cho phép xuất hiện trên bản đồ"
        );
        assert_eq!(
            WorldError::PetStatusUnsupported(PetStatus::Htvv).to_string(),
            "Trạng thái đệ tử hợp thể vĩnh viễn không cho phép xuất hiện trên bản đồ"
        );
        assert_eq!(
            WorldError::Combat(CombatError::InsufficientHp {
                required: 100,
                available: 50,
            })
            .to_string(),
            "Không đủ HP: cần 100, hiện có 50"
        );
    }
}
