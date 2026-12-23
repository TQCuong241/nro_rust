use nro_data::GameCatalog;
use nro_domain::{
    AccountId, BEERUS_SET_OPTION_IDS, Gender, ItemOption, ItemStack, ItemTemplateId, PetSnapshot,
    PointCalculationState,
};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use nro_services::{
    ClientProfile, ItemTransferKind, encode_item_bag_update, encode_item_updates, transfer_item,
};
use std::{path::PathBuf, sync::OnceLock};

fn catalog() -> &'static GameCatalog {
    static CATALOG: OnceLock<GameCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        GameCatalog::from_nosql_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"))
            .unwrap()
    })
}

fn equipment() -> Vec<ItemStack> {
    [555, 556, 562, 563, 561]
        .into_iter()
        .enumerate()
        .map(|(slot, template_id)| ItemStack {
            slot: slot as u16,
            template_id: ItemTemplateId(template_id),
            quantity: 1,
            options: BEERUS_SET_OPTION_IDS
                .into_iter()
                .map(|option_id| ItemOption {
                    option_id,
                    param: 0,
                })
                .collect(),
            created_at_ms: 1,
        })
        .collect()
}

fn fixture() -> (MemoryPlayerRepository, nro_domain::PlayerSnapshot) {
    let repository = MemoryPlayerRepository::new();
    repository
        .create(&NewPlayer {
            account_id: AccountId(1),
            name: "BeerusCheck".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
    player.power = 20_000_000_000;
    player.base_damage = 1_000;
    player.equipment.clear();
    player.equipment_slot_created_at_ms.fill(0);
    player.inventory.clear();
    player.inventory_slot_created_at_ms.fill(0);
    (repository, player)
}

fn pet() -> PetSnapshot {
    PetSnapshot {
        type_pet: 0,
        gender: 0,
        name: "BeerusDisciple".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: 1,
        limit_power: 1,
        power: 20_000_000_000,
        potential: 0,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: 10_000,
        base_mp: 10_000,
        base_damage: 1_000,
        base_defense: 100,
        base_critical: 5,
        point_state: PointCalculationState::default(),
        hp: 10_000,
        mp: 10_000,
        equipment: Vec::new(),
        equipment_capacity: 7,
        equipment_slot_created_at_ms: vec![0; 7],
        skills: Vec::new(),
    }
}

#[test]
fn beerus_owner_and_disciple_apply_each_tier_once_and_remove_it_immediately() {
    let (_, base) = fixture();
    for (pieces, expected) in [
        (0, 1_000),
        (1, 1_000),
        (2, 1_200),
        (3, 1_200),
        (4, 1_350),
        (5, 1_600),
    ] {
        let mut player = base.clone();
        player.equipment = equipment().into_iter().take(pieces).collect();
        player.setup_clothes();
        player.refresh_derived_vitals_at(1_000);
        let mut disciple = pet();
        disciple.equipment = player.equipment.clone();
        disciple.setup_clothes();
        disciple.refresh_derived_vitals();
        assert_eq!(player.derived_stats_at(1_000).attack, expected);
        assert_eq!(disciple.derived_stats().attack, expected);
        assert_eq!(
            player.activation_set_bonuses().critical_damage_percent,
            (expected / 10 - 100) as i16
        );
        assert_eq!(
            disciple.activation_set_bonuses().critical_damage_percent,
            (expected / 10 - 100) as i16
        );
        assert_eq!(disciple.derived_stats().critical, 5);
        player.equipment.clear();
        player.setup_clothes();
        player.refresh_derived_vitals_at(2_000);
        disciple.equipment.clear();
        disciple.setup_clothes();
        disciple.refresh_derived_vitals();
        assert_eq!(player.derived_stats_at(2_000).attack, 1_000);
        assert_eq!(disciple.derived_stats().attack, 1_000);
    }
}

#[test]
fn beerus_equipping_unequipping_and_repository_roundtrip_preserve_options_and_stats() {
    let (repository, mut player) = fixture();
    player.inventory = equipment();
    for slot in 0..5 {
        transfer_item(
            catalog(),
            &mut player,
            ItemTransferKind::BagToBody,
            slot,
            1_000,
        )
        .unwrap();
    }
    assert_eq!(player.derived_stats_at(1_000).attack, 1_600);
    repository.save(&player, player.version).unwrap();
    let mut restored = repository.load_by_account(AccountId(1)).unwrap().unwrap();
    assert_eq!(restored.equipment, player.equipment);
    restored.setup_clothes();
    restored.refresh_derived_vitals_at(2_000);
    assert_eq!(restored.derived_stats_at(2_000).attack, 1_600);
    transfer_item(
        catalog(),
        &mut restored,
        ItemTransferKind::BodyToBag,
        2,
        2_000,
    )
    .unwrap();
    assert_eq!(restored.derived_stats_at(2_000).attack, 1_350);
    assert_eq!(
        restored.activation_set_bonuses().critical_damage_percent,
        35
    );
    transfer_item(
        catalog(),
        &mut restored,
        ItemTransferKind::BagToBody,
        0,
        3_000,
    )
    .unwrap();
    assert_eq!(restored.derived_stats_at(3_000).attack, 1_600);
}

#[test]
fn beerus_option_templates_support_both_legacy_and_extended_clients() {
    let message = encode_item_updates(catalog()).unwrap().remove(0);
    for extended in [false, true] {
        let selected = message.clone().with_extended_item_options(extended);
        let mut reader = selected.reader();
        assert_eq!(reader.read_u8().unwrap(), 8);
        assert_eq!(reader.read_u8().unwrap(), 35);
        assert_eq!(reader.read_u8().unwrap(), 0);
        let count = reader.read_u8().unwrap();
        let count = if count == 0 {
            reader.read_u16().unwrap() as usize
        } else {
            count as usize
        };
        assert_eq!(count, if extended { 277 } else { 255 });
        for index in 0..count {
            assert_eq!(
                reader.read_utf().unwrap(),
                catalog().item_options[index].name
            );
            assert_eq!(
                reader.read_i8().unwrap(),
                catalog().item_options[index].option_type
            );
        }
        assert_eq!(reader.remaining(), 0);
    }
}

#[test]
fn beerus_inventory_keeps_ids_and_alignment_with_all_economy_and_option_modes() {
    let (_, mut player) = fixture();
    player.inventory_capacity = 2;
    player.inventory_slot_created_at_ms = vec![0; 2];
    player.inventory = vec![equipment().remove(0)];
    let message = encode_item_bag_update(catalog(), &player).unwrap();
    for extended in [false, true] {
        for economy in [false, true] {
            let selected = message
                .clone()
                .with_extended_item_options(extended)
                .with_wide_numbers(true, economy);
            let mut reader = selected.reader();
            assert_eq!(reader.read_u8().unwrap(), 0);
            assert_eq!(reader.read_u8().unwrap(), 2);
            assert_eq!(reader.read_i16().unwrap(), 555);
            assert_eq!(
                if economy {
                    reader.read_i64().unwrap()
                } else {
                    i64::from(reader.read_i32().unwrap())
                },
                1
            );
            reader.read_utf().unwrap();
            reader.read_utf().unwrap();
            assert_eq!(reader.read_u8().unwrap(), 4);
            for expected in BEERUS_SET_OPTION_IDS {
                let prefix = reader.read_u8().unwrap();
                assert_eq!(prefix, if extended { 255 } else { 73 });
                if extended {
                    assert_eq!(reader.read_u16().unwrap(), expected as u16);
                }
                assert_eq!(reader.read_u16().unwrap(), 0);
            }
            assert_eq!(reader.read_i16().unwrap(), -1);
            assert_eq!(reader.remaining(), 0);
        }
    }
}

#[test]
fn beerus_extended_options_require_an_exact_advertised_capability() {
    for (platform, supported) in [
        ("desktop|2.3.7", false),
        ("desktop|2.3.7|not-options16", false),
        ("options16|2.3.7", false),
        ("desktop|2.3.7|stats64|economy64|options16", true),
    ] {
        let profile = ClientProfile {
            client_type: 1,
            zoom_level: 4,
            is_gprs: false,
            width: 800,
            height: 600,
            is_qwerty: true,
            is_touch: true,
            platform: platform.to_owned(),
        };
        assert_eq!(profile.supports_extended_item_options(), supported);
        assert_eq!(profile.version_code(), 237);
    }
}
