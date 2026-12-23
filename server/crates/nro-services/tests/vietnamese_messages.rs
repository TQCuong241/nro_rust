use nro_data::GameCatalog;
use nro_domain::{CombatError, DomainError, Gender};
use nro_services::{
    ConsignmentError, ItemUseError, PetPointStat, PetPointUpgradeError, PointUpgradeError,
    ServiceError, SocialMutationError, TechniqueError, encode_notice, encode_shop,
};
use std::path::PathBuf;

#[test]
fn vietnamese_domain_and_combat_errors_keep_amounts() {
    assert_eq!(DomainError::InventoryFull.to_string(), "Hành trang đã đầy");
    assert_eq!(
        DomainError::InsufficientFunds.to_string(),
        "Bạn không đủ tiền"
    );
    assert_eq!(
        CombatError::InsufficientMana {
            required: 150,
            available: 25,
        }
        .to_string(),
        "Không đủ KI: cần 150, hiện có 25"
    );
    assert_eq!(
        CombatError::Cooldown { remaining_ms: 500 }.to_string(),
        "Kỹ năng còn 500 mili giây hồi chiêu"
    );
}

#[test]
fn vietnamese_player_stat_limit_errors_preserve_internal_keys() {
    for (key, label) in [
        ("HP", "HP"),
        ("KI", "KI"),
        ("damage", "Sức đánh"),
        ("defense", "Giáp"),
        ("critical", "Chí mạng"),
    ] {
        assert_eq!(
            PointUpgradeError::LimitReached(key).to_string(),
            format!("{label} đã đạt giới hạn sức mạnh")
        );
    }
}

#[test]
fn vietnamese_pet_stat_errors_do_not_expose_debug_names() {
    for (stat, name) in [
        (PetPointStat::Health, "HP"),
        (PetPointStat::Energy, "KI"),
        (PetPointStat::Damage, "sức đánh"),
        (PetPointStat::Defense, "giáp"),
        (PetPointStat::Critical, "chí mạng"),
    ] {
        assert_eq!(
            PetPointUpgradeError::LimitReached(stat).to_string(),
            format!("Chỉ số {name} của đệ tử đã đạt giới hạn")
        );
    }
    assert_eq!(
        PetPointUpgradeError::InsufficientPotential {
            required: 80,
            available: 30,
        }
        .to_string(),
        "Đệ tử cần 80 tiềm năng nhưng hiện chỉ có 30"
    );
}

#[test]
fn vietnamese_item_and_intrinsic_errors_preserve_requirements() {
    assert_eq!(
        ItemUseError::SkillLevelRequired {
            expected: 2,
            found: 3,
        }
        .to_string(),
        "Bạn cần học kỹ năng cấp 2 trước khi học cấp 3"
    );
    assert_eq!(
        ItemUseError::TimedEffectConflict {
            active_multiplier: 2,
            requested_multiplier: 3,
        }
        .to_string(),
        "Nước thánh x2 đang có hiệu lực, không thể dùng loại x3"
    );
    assert_eq!(
        TechniqueError::InsufficientGold {
            required: 1000,
            available: 500,
        }
        .to_string(),
        "Ma trận tuyệt kỹ cần 1000 vàng, bạn hiện có 500"
    );
}

#[test]
fn vietnamese_social_consignment_and_login_errors() {
    assert_eq!(ServiceError::Unauthorized.to_string(), "Bạn chưa đăng nhập");
    assert_eq!(
        SocialMutationError::TargetOffline.to_string(),
        "Người chơi được chọn đang ngoại tuyến"
    );
    assert_eq!(
        ConsignmentError::PowerRequired.to_string(),
        "Bạn cần 17 tỷ sức mạnh để mua vật phẩm ký gửi"
    );
    assert_eq!(
        ConsignmentError::CannotBuyOwnListing.to_string(),
        "Bạn không thể mua vật phẩm do chính mình ký gửi"
    );
}

#[test]
fn vietnamese_notices_round_trip_accents_and_line_breaks() {
    let text = "Cửa hàng\nThú cưng\nBạn cần đăng nhập trước khi cộng chỉ số đệ tử";
    let message = encode_notice(text).unwrap();
    assert_eq!(message.command, -25);
    let mut reader = message.reader();
    assert_eq!(reader.read_utf().unwrap(), text);
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn vietnamese_legacy_shop_tabs_preserve_catalog_keys() {
    let catalog =
        GameCatalog::from_nosql_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"))
            .unwrap();
    for (shop_id, tab_id, expected) in [
        (25, 31, "Thú cưng"),
        (28, 43, "Cửa hàng\nThầy"),
        (32, 47, "Cửa hàng\nOsin"),
        (33, 48, "Cửa hàng\nQuốc Vương"),
    ] {
        let mut shop = catalog.shops[&shop_id].clone();
        shop.tabs.retain(|tab| tab.id == tab_id);
        let original_name = shop.tabs[0].name.clone();
        let original_tag = shop.tag_name.clone();
        let message = encode_shop(&catalog, &shop, Gender::Earth, true).unwrap();
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), shop.shop_type as u8);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_utf().unwrap(), expected);
        assert_eq!(shop.tabs[0].name, original_name);
        assert_eq!(shop.tag_name, original_tag);
    }
}
