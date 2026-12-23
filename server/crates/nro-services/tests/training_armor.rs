use nro_data::GameCatalog;
use nro_domain::{
    AccountId, Gender, ItemOption, ItemStack, LearnedSkill, PlayerSnapshot, SkillTemplateId,
    TRAINING_ARMOR_4_TEMPLATE_ID,
};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use nro_services::{ItemTransferError, ItemTransferKind, transfer_item};
use std::path::Path;

fn fixture() -> (GameCatalog, PlayerSnapshot) {
    let catalog =
        GameCatalog::from_nosql_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
            .unwrap();
    let repository = MemoryPlayerRepository::new();
    repository
        .create(&NewPlayer {
            account_id: AccountId(1),
            name: "armorcheck".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
    player.power = 150_000_000;
    player.base_damage = 1_000;
    player.equipment.clear();
    player.equipment_slot_created_at_ms.fill(0);
    player.inventory = vec![ItemStack {
        slot: 0,
        template_id: TRAINING_ARMOR_4_TEMPLATE_ID,
        quantity: 1,
        options: vec![ItemOption {
            option_id: 9,
            param: 0,
        }],
        created_at_ms: 0,
    }];
    player.skills = vec![LearnedSkill {
        template_id: SkillTemplateId(0),
        point: 1,
        last_used_at_ms: 70_001,
        current_level: 0,
    }];
    player.refresh_derived_vitals_at(90_000);
    (catalog, player)
}

#[test]
fn training_armor_four_catalog_and_santa_offers_are_complete() {
    let (catalog, _) = fixture();
    let template = &catalog.items[&TRAINING_ARMOR_4_TEMPLATE_ID];
    assert_eq!(template.item_type, 32);
    assert_eq!(template.gender, 3);
    assert_eq!(template.power_required, 150_000_000);
    assert_eq!(template.icon_id, nro_domain::TRAINING_ARMOR_4_ICON_ID);
    let offers = catalog
        .shops
        .values()
        .flat_map(|shop| {
            shop.tabs.iter().flat_map(move |tab| {
                tab.offers
                    .iter()
                    .filter(|offer| offer.item_id == TRAINING_ARMOR_4_TEMPLATE_ID)
                    .map(move |offer| (shop.id, tab.id, offer))
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(offers.len(), 2);
    for (shop_id, tab_id, offer) in offers {
        assert_eq!((shop_id, tab_id), (9, 25));
        assert!(
            offer
                .options
                .iter()
                .any(|option| option.option_id == 9 && option.param == 0)
        );
    }
}

#[test]
fn training_armor_four_equips_charges_boosts_after_removal_and_expires() {
    let (catalog, mut player) = fixture();
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::BagToBody,
        0,
        90_000,
    )
    .unwrap();
    assert_eq!(player.derived_stats_at(90_000).attack, 600);
    assert!(player.charge_training_armor_after_attack(90_000));
    assert_eq!(
        player
            .equipment
            .iter()
            .find(|item| item.slot == 6)
            .unwrap()
            .options[0]
            .param,
        1
    );
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::BodyToBag,
        6,
        90_001,
    )
    .unwrap();
    assert_eq!(player.derived_stats_at(90_001).attack, 1_400);
    for _ in 0..3 {
        player.refresh_derived_vitals_at(90_001);
        assert_eq!(player.derived_stats_at(90_001).attack, 1_400);
    }
    player.sweep_training_armor();
    player.refresh_derived_vitals_at(150_001);
    assert_eq!(player.derived_stats_at(150_001).attack, 1_000);
    assert_eq!(player.inventory[0].options[0].param, 0);
    assert!(!player.charge_training_armor_after_attack(150_001));
}

#[test]
fn training_armor_charge_requires_recent_attack_and_stops_at_one_thousand_minutes() {
    let (catalog, mut player) = fixture();
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::BagToBody,
        0,
        90_000,
    )
    .unwrap();
    let wearing = player.clone();
    for (template_id, last_used) in [(8, 89_999), (0, 0), (0, 60_000), (0, 90_001)] {
        player = wearing.clone();
        player.skills[0].template_id = SkillTemplateId(template_id);
        player.skills[0].last_used_at_ms = last_used;
        let before = player.clone();
        assert!(!player.charge_training_armor_after_attack(90_000));
        assert_eq!(player, before);
    }
    player = wearing;
    player
        .equipment
        .iter_mut()
        .find(|item| item.slot == 6)
        .unwrap()
        .options[0]
        .param = 999;
    assert!(player.charge_training_armor_after_attack(90_000));
    assert!(!player.charge_training_armor_after_attack(90_000));
    assert_eq!(
        player
            .equipment
            .iter()
            .find(|item| item.slot == 6)
            .unwrap()
            .options[0]
            .param,
        1_000
    );
}

#[test]
fn training_armor_four_rejects_low_power_and_full_bag_atomically() {
    let (catalog, mut player) = fixture();
    player.power = 149_999_999;
    let before = player.clone();
    assert_eq!(
        transfer_item(
            &catalog,
            &mut player,
            ItemTransferKind::BagToBody,
            0,
            90_000
        ),
        Err(ItemTransferError::InsufficientPower)
    );
    assert_eq!(player, before);
    player.power = 150_000_000;
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::BagToBody,
        0,
        90_000,
    )
    .unwrap();
    for slot in 0..player.inventory_capacity {
        player.inventory.push(ItemStack {
            slot: u16::try_from(slot).unwrap(),
            template_id: nro_domain::ItemTemplateId(193),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        });
    }
    let before = player.clone();
    assert_eq!(
        transfer_item(
            &catalog,
            &mut player,
            ItemTransferKind::BodyToBag,
            6,
            90_001
        ),
        Err(ItemTransferError::InventoryFull)
    );
    assert_eq!(player, before);
}

#[test]
fn training_armor_all_tiers_expire_after_slot_changes_and_storage() {
    for (template_id, bonus) in [(529, 100), (530, 200), (531, 300), (1799, 400), (1802, 500)] {
        for stored in [false, true] {
            let (catalog, mut player) = fixture();
            player.inventory[0].template_id = nro_domain::ItemTemplateId(template_id);
            transfer_item(
                &catalog,
                &mut player,
                ItemTransferKind::BagToBody,
                0,
                90_000,
            )
            .unwrap();
            assert!(player.charge_training_armor_after_attack(90_000));
            transfer_item(
                &catalog,
                &mut player,
                ItemTransferKind::BodyToBag,
                6,
                90_001,
            )
            .unwrap();
            if stored {
                transfer_item(&catalog, &mut player, ItemTransferKind::BagToBox, 0, 90_002)
                    .unwrap();
            }
            player.refresh_derived_vitals_at(90_002);
            assert_eq!(player.derived_stats_at(90_002).attack, 1_000 + bonus);
            player.sweep_training_armor();
            player.refresh_derived_vitals_at(150_002);
            assert_eq!(
                player.derived_stats_at(150_002).attack,
                1_000,
                "template={template_id} stored={stored}"
            );
        }
    }
}

#[test]
fn training_armor_five_catalog_offers_have_requested_stats_and_preserve_prices() {
    let (catalog, _) = fixture();
    let armor = &catalog.items[&nro_domain::TRAINING_ARMOR_5_TEMPLATE_ID];
    assert_eq!(armor.name, "Giáp tập luyện cấp 5");
    assert_eq!((armor.item_type, armor.gender), (32, 3));
    assert_eq!(armor.icon_id, nro_domain::TRAINING_ARMOR_5_ICON_ID);
    assert_eq!(
        armor.power_required,
        catalog.items[&TRAINING_ARMOR_4_TEMPLATE_ID].power_required
    );
    let mut count = 0;
    for tab in catalog.shops.values().flat_map(|shop| &shop.tabs) {
        for offer in tab
            .offers
            .iter()
            .filter(|offer| offer.item_id == nro_domain::TRAINING_ARMOR_5_TEMPLATE_ID)
        {
            let previous = tab
                .offers
                .iter()
                .find(|other| {
                    other.item_id == TRAINING_ARMOR_4_TEMPLATE_ID
                        && other.currency_type == offer.currency_type
                })
                .unwrap();
            assert_eq!(offer.cost, previous.cost);
            assert_eq!(offer.icon_item_id, nro_domain::TRAINING_ARMOR_5_TEMPLATE_ID);
            assert_eq!(
                offer
                    .options
                    .iter()
                    .map(|option| (option.option_id, option.param))
                    .collect::<Vec<_>>(),
                [(77, 15), (103, 15), (94, 5), (47, 50_000), (9, 0)],
            );
            count += 1;
        }
    }
    assert_eq!(count, 2);
}

#[test]
fn training_armor_five_worn_stats_removal_bonus_and_expiration_are_distinct() {
    let (catalog, mut player) = fixture();
    player.base_hp = 1_000;
    player.base_mp = 2_000;
    player.base_defense = 50;
    let offer = catalog
        .shops
        .values()
        .flat_map(|shop| &shop.tabs)
        .flat_map(|tab| &tab.offers)
        .find(|offer| offer.item_id == nro_domain::TRAINING_ARMOR_5_TEMPLATE_ID)
        .unwrap();
    player.inventory[0].template_id = offer.item_id;
    player.inventory[0].options = offer
        .options
        .iter()
        .map(|option| ItemOption {
            option_id: option.option_id,
            param: option.param,
        })
        .collect();
    player.refresh_derived_vitals_at(90_000);
    let before = player.derived_stats_at(90_000);
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::BagToBody,
        0,
        90_000,
    )
    .unwrap();
    let worn = player.derived_stats_at(90_000);
    assert_eq!((worn.max_hp, worn.max_mp, worn.attack), (1_150, 2_300, 600));
    assert_eq!(worn.defense, before.defense + 50_000);
    assert_eq!(
        player
            .combat_technique_bonuses_at(90_000)
            .damage_reduction_percent,
        50
    );
    assert!(player.charge_training_armor_after_attack(90_000));
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::BodyToBag,
        6,
        90_001,
    )
    .unwrap();
    for _ in 0..3 {
        player.refresh_derived_vitals_at(90_001);
        let removed = player.derived_stats_at(90_001);
        assert_eq!(
            (removed.max_hp, removed.max_mp, removed.attack),
            (1_000, 2_000, 1_500)
        );
        assert_eq!(removed.defense, before.defense);
        assert_eq!(
            player
                .combat_technique_bonuses_at(90_001)
                .damage_reduction_percent,
            0
        );
    }
    player.sweep_training_armor();
    player.refresh_derived_vitals_at(150_001);
    assert_eq!(player.derived_stats_at(150_001).attack, 1_000);
    assert_eq!(
        player.inventory[0]
            .options
            .iter()
            .find(|option| option.option_id == 9)
            .unwrap()
            .param,
        0
    );
}
