use nro_data::GameCatalog;
use nro_domain::{AccountId, Gender, ItemStack, PlayerSnapshot};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use nro_services::{BagItemSelection, ItemUseError, ItemUseOutcome, use_bag_item};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn load_catalog() -> GameCatalog {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    GameCatalog::from_nosql_dir(&path).expect("failed to load catalog from data")
}

fn create_test_player() -> PlayerSnapshot {
    let repo = MemoryPlayerRepository::new();
    repo.create(&NewPlayer {
        account_id: AccountId(1),
        name: "tester".to_owned(),
        gender: Gender::Earth,
        head: 0,
    })
    .unwrap();
    repo.load_by_account(AccountId(1)).unwrap().unwrap()
}

#[test]
fn test_all_catalog_items_coverage_matrix() {
    let catalog = load_catalog();
    assert!(!catalog.items.is_empty(), "catalog items must not be empty");

    let mut supported_count = 0;
    let mut unsupported_count = 0;
    let mut classification_by_type: BTreeMap<i8, usize> = BTreeMap::new();

    for item in catalog.items.values() {
        *classification_by_type.entry(item.item_type).or_default() += 1;

        let mut player = create_test_player();
        // Place item in bag slot 0
        player.inventory = vec![ItemStack {
            slot: 0,
            template_id: item.id,
            quantity: 10,
            options: Vec::new(),
            created_at_ms: 0,
        }];

        let result = use_bag_item(&catalog, &mut player, BagItemSelection::Slot(0), 1_000_000);

        match result {
            Ok(ItemUseOutcome { .. }) => {
                supported_count += 1;
            }
            #[allow(clippy::unnested_or_patterns)]
            Err(
                ItemUseError::UnsupportedItemType(_)
                | ItemUseError::UnsupportedTimedItem(_)
                | ItemUseError::UnsupportedSkillBook(_)
                | ItemUseError::UnsupportedSatellite(_)
                | ItemUseError::UnsupportedPetSkillBook(_)
                | ItemUseError::UnsupportedKraiCapsule(_)
                | ItemUseError::UnsupportedGoldBar(_)
                | ItemUseError::UnsupportedMysteriousCapsule(_)
                | ItemUseError::UnsupportedRewardBox(_)
                | ItemUseError::UnsupportedNormalPetChange(_)
                | ItemUseError::UnsupportedAutoTrainingItem(_)
                | ItemUseError::UnsupportedSuperDivineWater(_)
                | ItemUseError::UnsupportedDivineSetBox(_),
            ) => {
                unsupported_count += 1;
            }
            // Handled or conditioned errors (e.g. requires disciple, full health, wrong gender, etc.)
            // also indicate that the item was recognized and handled!
            // Explicitly recognized gameplay conditions (disciple, health, gender, capacity, etc.)
            Err(
                ItemUseError::TimedEffectConflict { .. }
                | ItemUseError::TimedMealAlreadyActive
                | ItemUseError::ProtectedItem
                | ItemUseError::BeanUnavailable
                | ItemUseError::StaminaAboveHalf
                | ItemUseError::SkillBookGenderMismatch
                | ItemUseError::InvalidSkillBookLevel(_)
                | ItemUseError::SkillUnavailable(_)
                | ItemUseError::SkillAlreadyMaxed(_)
                | ItemUseError::SkillLevelRequired { .. }
                | ItemUseError::InvalidGoldBarQuantity
                | ItemUseError::GoldLimitReached
                | ItemUseError::AutoTrainingDurationMissing
                | ItemUseError::MissingPowerLimit(_)
                | ItemUseError::InvalidPlanet(_)
                | ItemUseError::InvalidActivationSet { .. }
                | ItemUseError::PetUnavailable
                | ItemUseError::PetSkillUnavailable(_)
                | ItemUseError::PetSkillAlreadyMaxed(_)
                | ItemUseError::PetSkillNotLearned(_)
                | ItemUseError::InventoryFull
                | ItemUseError::InventorySpaceRequired(_)
                | ItemUseError::InsufficientPower,
            ) => {
                supported_count += 1;
            }
            Err(other) => {
                panic!(
                    "Uncategorized or anomalous error variant encountered for item {}: {:?}",
                    item.id.0, other
                );
            }
        }
    }

    println!("====================================================");
    println!("   ITEM CATALOG USE COVERAGE MATRIX");
    println!("   Total catalog templates : {}", catalog.items.len());
    println!("   Supported or Handled    : {supported_count}");
    println!("   Intentionally Unhandled : {unsupported_count}");
    println!("   Item Types breakdown    : {classification_by_type:?}");
    println!("====================================================");

    assert!(supported_count > 0, "must support usable items");
    assert_eq!(
        supported_count + unsupported_count,
        catalog.items.len(),
        "all items must be accounted for"
    );
}
