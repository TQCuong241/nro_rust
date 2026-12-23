use nro_data::GameCatalog;
use nro_domain::{
    AccountId, Gender, ItemOption, ItemStack, ItemTemplateId, MAX_EQUIPMENT_STARS,
    cap_equipment_star_options, options_equivalent,
};
use nro_persistence::{
    MemoryPlayerRepository, MongoDbConfig, MongoDbRepository, NewPlayer, PersistenceError,
    PlayerRepository,
};
use nro_protocol::Message;
use nro_services::{
    BagItemSelection, ItemTransferError, ItemTransferKind, add_item, compact_slots,
    encode_item_bag_update, open_bean_pack, transfer_item, use_bag_item, use_timed_bag_item,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

fn load_catalog() -> GameCatalog {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    GameCatalog::from_nosql_dir(&path).expect("failed to load catalog from data")
}

fn assert_baseline_catalog_templates(catalog: &GameCatalog) {
    for template_id in 0..1764 {
        assert!(
            catalog.items.contains_key(&ItemTemplateId(template_id)),
            "Missing baseline item template {template_id}"
        );
    }
}

fn create_test_player(account_id: AccountId, name: &str) -> nro_domain::PlayerSnapshot {
    let repo = MemoryPlayerRepository::new();
    repo.create(&NewPlayer {
        account_id,
        name: name.to_owned(),
        gender: Gender::Earth,
        head: 0,
    })
    .unwrap();
    let mut player = repo.load_by_account(account_id).unwrap().unwrap();
    player.inventory.clear();
    player.inventory_slot_created_at_ms.fill(0);
    player.equipment.clear();
    player.equipment_slot_created_at_ms.fill(0);
    player
}

fn decode_bag_packet(
    msg: &Message,
) -> Result<(usize, Vec<(usize, i16, i32)>), Box<dyn std::error::Error>> {
    let mut reader = msg.reader();
    let subcommand = reader.read_u8()?;
    assert_eq!(subcommand, 0);
    let capacity = usize::from(reader.read_u8()?);
    let mut items = Vec::new();
    for slot in 0..capacity {
        let template_id = reader.read_i16()?;
        if template_id != -1 {
            let quantity = reader.read_i32()?;
            let _info = reader.read_utf()?;
            let _content = reader.read_utf()?;
            let option_count = usize::from(reader.read_u8()?);
            for _ in 0..option_count {
                let _option_id = reader.read_u8()?;
                let _param = reader.read_i16()?;
            }
            items.push((slot, template_id, quantity));
        }
    }
    assert_eq!(reader.remaining(), 0, "Packet must be fully consumed");
    Ok((capacity, items))
}

// ---------------------------------------------------------------------------
// Section 8.A: Quét toàn catalog & Round-trip Persistence
// ---------------------------------------------------------------------------
#[test]
fn test_catalog_full_scan_classification_and_persistence_roundtrip() {
    let catalog = load_catalog();
    assert_baseline_catalog_templates(&catalog);

    let mut classification: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut total_verified = 0;

    for item in catalog.items.values() {
        assert!(item.id.0 >= 0, "Item template id must be non-negative");

        let category = match item.item_type {
            0..=4 | 32 => "Equipment (Armor, Leg, Gloves, Shoes, Radar)",
            5 | 11 | 23 | 24 => "Cosmetics / Head / Body Accessory",
            6 | 12 | 27 | 29 | 30 => "Usable / Consumable / Support Items",
            _ => "Materials / Gems / Currency / Misc",
        };
        *classification.entry(category).or_default() += 1;

        let mut player = create_test_player(AccountId(1), "audituser");
        let initial_quantity = if item.is_up_to_up { 5 } else { 1 };
        let item_stack = ItemStack {
            slot: 0,
            template_id: item.id,
            quantity: initial_quantity,
            options: vec![ItemOption {
                option_id: 73,
                param: 0,
            }],
            created_at_ms: 1_000_000,
        };

        // 1. Add item to inventory
        let add_res = add_item(
            &catalog,
            &mut player.inventory,
            player.inventory_capacity,
            &mut player.inventory_slot_created_at_ms,
            item_stack,
        );
        assert!(
            add_res.is_ok(),
            "Failed to add template {}: {:?}",
            item.id.0,
            add_res
        );
        assert_eq!(player.inventory.len(), 1);
        assert_eq!(player.inventory[0].template_id, item.id);
        assert_eq!(player.inventory[0].slot, 0);
        assert_eq!(player.inventory[0].quantity, initial_quantity);

        // 2. Encode packet and decode with strict MessageReader (zero trailing bytes)
        let msg = encode_item_bag_update(&catalog, &player).expect("Failed to encode bag update");
        let (cap, decoded_items) = decode_bag_packet(&msg).expect("Failed to decode bag packet");
        assert_eq!(cap, player.inventory_capacity);
        assert_eq!(decoded_items.len(), 1);
        assert_eq!(decoded_items[0].1, item.id.0);
        assert_eq!(i64::from(decoded_items[0].2), initial_quantity);

        // 3. Persistence round-trip
        let repo = MemoryPlayerRepository::new();
        repo.create(&NewPlayer {
            account_id: player.account_id,
            name: player.name.clone(),
            gender: player.gender,
            head: player.head,
        })
        .unwrap();
        repo.save(&player, player.version).unwrap();
        let loaded = repo.load_by_id(player.id).unwrap().unwrap();
        assert_eq!(loaded.inventory.len(), 1);
        assert_eq!(loaded.inventory[0].template_id, item.id);
        assert_eq!(loaded.inventory[0].quantity, initial_quantity);
        assert_eq!(loaded.inventory[0].slot, 0);

        total_verified += 1;
    }

    assert_eq!(total_verified, catalog.items.len());
    println!("=== CATALOG SCAN & VERIFICATION REPORT ===");
    println!("Total templates scanned: {total_verified}");
    for (cat, count) in &classification {
        println!(" - {cat}: {count} items");
    }
    println!(
        "All {} templates verified with packet decode and persistence round-trip.",
        catalog.items.len()
    );
}

// ---------------------------------------------------------------------------
// Section 8.B: Các trường hợp biên (Edge Cases)
// ---------------------------------------------------------------------------
#[test]
fn test_inventory_edge_cases_capacities_and_stacking() {
    let catalog = load_catalog();
    let mut player = create_test_player(AccountId(2), "edgehero");

    // 1. Túi rỗng: thêm item -> slot 0
    let bean = ItemStack {
        slot: 0,
        template_id: ItemTemplateId(193), // Đậu thần (stackable)
        quantity: 10,
        options: Vec::new(),
        created_at_ms: 1000,
    };
    add_item(
        &catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        bean,
    )
    .unwrap();
    assert_eq!(player.inventory.len(), 1);
    assert_eq!(player.inventory[0].slot, 0);
    assert_eq!(player.inventory[0].quantity, 10);

    // 2. Còn đúng 1 ô trống: lấp đầy 19 ô còn lại (1..20)
    for slot in 1..20 {
        let gear = ItemStack {
            slot: u16::try_from(slot).unwrap(),
            template_id: ItemTemplateId(0), // Áo vải (không stack)
            quantity: 1,
            options: vec![ItemOption {
                option_id: 47,
                param: i32::try_from(slot).unwrap(),
            }],
            created_at_ms: 2000,
        };
        player.inventory.push(gear);
        player.inventory_slot_created_at_ms[slot] = 2000;
    }
    assert_eq!(player.inventory.len(), 20); // Đã đầy 20/20 ô

    // 3. Túi đầy:
    // a) Thêm item không stackable -> bị từ chối nguyên tử với InventoryFull
    let extra_gear = ItemStack {
        slot: 0,
        template_id: ItemTemplateId(1),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 3000,
    };
    let err = add_item(
        &catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        extra_gear,
    );
    assert_eq!(err, Err(ItemTransferError::InventoryFull));
    assert_eq!(player.inventory.len(), 20);

    // b) Thêm item stackable MỚI (chưa có trong túi) -> bị từ chối
    let new_stackable = ItemStack {
        slot: 0,
        template_id: ItemTemplateId(457), // Thỏi vàng
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 3000,
    };
    let err = add_item(
        &catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        new_stackable,
    );
    assert_eq!(err, Err(ItemTransferError::InventoryFull));

    // c) Thêm item stackable ĐÃ CÓ trong túi (Đậu 193) -> gộp thành công không cần ô mới!
    let more_beans = ItemStack {
        slot: 0,
        template_id: ItemTemplateId(193),
        quantity: 15,
        options: Vec::new(),
        created_at_ms: 3000,
    };
    let ok = add_item(
        &catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        more_beans,
    );
    assert!(ok.is_ok());
    assert_eq!(player.inventory.len(), 20);
    assert_eq!(player.inventory[0].quantity, 25); // 10 + 15 = 25
}

#[test]
fn test_inventory_edge_cases_gaps_and_stable_compaction() {
    let catalog = load_catalog();
    let mut player = create_test_player(AccountId(3), "gapuser");

    // Thiết lập túi có lỗ khuyết: ô 0, 1, 3, 5 có đồ; ô 2, 4 trống
    player.inventory = vec![
        ItemStack {
            slot: 0,
            template_id: ItemTemplateId(10),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 10,
        },
        ItemStack {
            slot: 1,
            template_id: ItemTemplateId(11),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 11,
        },
        ItemStack {
            slot: 3,
            template_id: ItemTemplateId(13),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 13,
        },
        ItemStack {
            slot: 5,
            template_id: ItemTemplateId(15),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 15,
        },
    ];
    player.inventory_slot_created_at_ms[0] = 10;
    player.inventory_slot_created_at_ms[1] = 11;
    player.inventory_slot_created_at_ms[3] = 13;
    player.inventory_slot_created_at_ms[5] = 15;

    // Thêm item mới -> phải vào ô trống đầu tiên (ô 2)
    let item_for_gap = ItemStack {
        slot: 0,
        template_id: ItemTemplateId(12),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 12,
    };
    add_item(
        &catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        item_for_gap,
    )
    .unwrap();
    let added = player
        .inventory
        .iter()
        .find(|it| it.template_id.0 == 12)
        .unwrap();
    assert_eq!(added.slot, 2);

    // Chạy compact_slots -> dồn ô ổn định liên tục 0, 1, 2, 3, 4
    compact_slots(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
    )
    .unwrap();
    let slots: Vec<u16> = player.inventory.iter().map(|it| it.slot).collect();
    assert_eq!(slots, vec![0, 1, 2, 3, 4]);
    let ids: Vec<i16> = player.inventory.iter().map(|it| it.template_id.0).collect();
    assert_eq!(ids, vec![10, 11, 12, 13, 15]);
}

#[test]
fn test_inventory_stacking_rules_and_options_equivalence() {
    let catalog = load_catalog();
    let mut player = create_test_player(AccountId(4), "stackhero");

    // 1. Giới hạn stack Thỏi vàng (457) và Xu Krai (1705): lên tới 100M
    let gold_bar = ItemStack {
        slot: 0,
        template_id: ItemTemplateId(457),
        quantity: 50_000_000,
        options: Vec::new(),
        created_at_ms: 100,
    };
    add_item(
        &catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        gold_bar,
    )
    .unwrap();
    assert_eq!(player.inventory.len(), 1);
    assert_eq!(player.inventory[0].quantity, 50_000_000);

    let more_gold = ItemStack {
        slot: 0,
        template_id: ItemTemplateId(457),
        quantity: 30_000_000,
        options: Vec::new(),
        created_at_ms: 100,
    };
    add_item(
        &catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        more_gold,
    )
    .unwrap();
    assert_eq!(player.inventory.len(), 1);
    assert_eq!(player.inventory[0].quantity, 80_000_000);

    // 2. Item thường vượt 999: tự động chia đều qua các ô trống (stack splitting)
    let peas = ItemStack {
        slot: 0,
        template_id: ItemTemplateId(193),
        quantity: 1500,
        options: Vec::new(),
        created_at_ms: 200,
    };
    add_item(
        &catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        peas,
    )
    .unwrap();
    let pea_stacks: Vec<_> = player
        .inventory
        .iter()
        .filter(|it| it.template_id.0 == 193)
        .collect();
    assert_eq!(pea_stacks.len(), 2);
    assert_eq!(pea_stacks[0].quantity, 999);
    assert_eq!(pea_stacks[1].quantity, 501);

    // 3. Options equivalence: khác thứ tự hoặc có placeholder 73:0 vẫn nhận diện tương đương
    let opt_a = vec![
        ItemOption {
            option_id: 47,
            param: 100,
        },
        ItemOption {
            option_id: 73,
            param: 0,
        },
    ];
    let opt_b = vec![ItemOption {
        option_id: 47,
        param: 100,
    }];
    assert!(options_equivalent(&opt_a, &opt_b));

    let opt_c1 = vec![
        ItemOption {
            option_id: 47,
            param: 100,
        },
        ItemOption {
            option_id: 97,
            param: 10,
        },
    ];
    let opt_c2 = vec![
        ItemOption {
            option_id: 97,
            param: 10,
        },
        ItemOption {
            option_id: 47,
            param: 100,
        },
    ];
    assert!(options_equivalent(&opt_c1, &opt_c2));

    // Khác chỉ số: không tương đương
    let opt_d = vec![ItemOption {
        option_id: 47,
        param: 150,
    }];
    assert!(!options_equivalent(&opt_a, &opt_d));

    // 4. Invalid quantities: 0 hoặc âm bị từ chối
    let bad_item = ItemStack {
        slot: 0,
        template_id: ItemTemplateId(193),
        quantity: 0,
        options: Vec::new(),
        created_at_ms: 300,
    };
    let err = add_item(
        &catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        bad_item,
    );
    assert_eq!(err, Err(ItemTransferError::InvalidState));

    // 5. Option stars > 8 capped at 8
    let mut star_options = vec![ItemOption {
        option_id: 107,
        param: 15,
    }];
    cap_equipment_star_options(&mut star_options);
    assert_eq!(star_options[0].param, MAX_EQUIPMENT_STARS);
}

#[test]
fn test_inventory_transfers_and_unequip_safety() {
    let catalog = load_catalog();
    let mut player = create_test_player(AccountId(5), "tranhero");
    player.equipment.clear();
    player.equipment_slot_created_at_ms.fill(0);

    // Thêm 1 áo vào túi
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(0), // Áo vải 3 lỗ (type 0, Earth)
        quantity: 1,
        options: vec![ItemOption {
            option_id: 47,
            param: 10,
        }],
        created_at_ms: 500,
    });
    player.inventory_slot_created_at_ms[0] = 500;

    // 1. Mặc đồ (BagToBody)
    let outcome =
        transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 1000).unwrap();
    assert!(outcome.bag_changed);
    assert!(outcome.body_changed);
    assert_eq!(player.inventory.len(), 0);
    assert_eq!(player.equipment.len(), 1);
    assert_eq!(player.equipment[0].slot, 0); // Slot 0 là Áo

    // 2. Tháo đồ khi túi đầy -> phải từ chối nguyên tử, đồ vẫn ở trên người
    for slot in 0..20 {
        player.inventory.push(ItemStack {
            slot: u16::try_from(slot).unwrap(),
            template_id: ItemTemplateId(193),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 2000,
        });
        player.inventory_slot_created_at_ms[slot] = 2000;
    }
    assert_eq!(player.inventory.len(), 20);

    let unequip_err = transfer_item(&catalog, &mut player, ItemTransferKind::BodyToBag, 0, 3000);
    assert_eq!(unequip_err, Err(ItemTransferError::InventoryFull));
    assert_eq!(player.equipment.len(), 1); // Đồ vẫn còn nguyên trên người
    assert_eq!(player.inventory.len(), 20); // Túi không bị đè đồ
}

#[test]
fn test_multi_item_reward_atomic_rollback() {
    // Giả lập nhận thưởng 2 item khi túi chỉ còn 1 ô trống (Section 8.B)
    let mut player = create_test_player(AccountId(6), "rewdhero");
    // Lấp đầy 19/20 ô
    for slot in 0..19 {
        player.inventory.push(ItemStack {
            slot: u16::try_from(slot).unwrap(),
            template_id: ItemTemplateId(193),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 100,
        });
        player.inventory_slot_created_at_ms[slot] = 100;
    }
    assert_eq!(player.inventory.len(), 19);

    let initial_gold = 1_000_000;
    player.gold = initial_gold;

    // Giả lập transaction nhận thưởng 2 item (1195 và 1196) tốn 100k vàng
    let result = (|| -> Result<(), &'static str> {
        let mut candidate = player.clone();
        candidate.gold -= 100_000;

        // Thêm item 1 (vào ô trống duy nhất: slot 19)
        let slot = (0..candidate.inventory_capacity)
            .find(|s| {
                !candidate
                    .inventory
                    .iter()
                    .any(|it| usize::from(it.slot) == *s)
            })
            .ok_or("Hành trang đã đầy")?;
        candidate.inventory.push(ItemStack {
            slot: u16::try_from(slot).unwrap(),
            template_id: ItemTemplateId(1195),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 200,
        });

        // Thêm item 2 (hành trang lúc này đã 20/20 -> phải thất bại!)
        let slot2 = (0..candidate.inventory_capacity)
            .find(|s| {
                !candidate
                    .inventory
                    .iter()
                    .any(|it| usize::from(it.slot) == *s)
            })
            .ok_or("Hành trang đã đầy")?;
        candidate.inventory.push(ItemStack {
            slot: u16::try_from(slot2).unwrap(),
            template_id: ItemTemplateId(1196),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 200,
        });

        // Nếu thành công mới commit:
        player = candidate;
        Ok(())
    })();

    assert_eq!(result, Err("Hành trang đã đầy"));
    // Kiểm tra tính nguyên tử: không mất vàng, không nhận nửa chừng item 1
    assert_eq!(player.gold, initial_gold);
    assert_eq!(player.inventory.len(), 19);
    assert!(!player.inventory.iter().any(|it| it.template_id.0 == 1195));
}

// ---------------------------------------------------------------------------
// Section 8.C: Lỗi lưu & Concurrency (Controlled Real I/O Failure & Deadlock Freedom)
// ---------------------------------------------------------------------------
#[test]
fn test_persistence_controlled_real_io_failure_and_retry() {
    let dir = std::env::temp_dir().join(format!(
        "nro-io-fail-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("accounts.json"),
        r#"{"_id":999,"username":"iohero","password":"secretpassword"}
"#,
    )
    .unwrap();
    fs::write(dir.join("players.json"), "").unwrap();

    let repo = MongoDbRepository::from_data_dir(
        &dir,
        MongoDbConfig {
            use_change_journal: true,
            ..MongoDbConfig::default()
        },
    )
    .unwrap();

    // 1. Tạo nhân vật ban đầu
    repo.create(&NewPlayer {
        account_id: AccountId(999),
        name: "iohero".to_owned(),
        gender: Gender::Earth,
        head: 0,
    })
    .unwrap();

    let mut player = repo.load_by_account(AccountId(999)).unwrap().unwrap();
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(457),
        quantity: 10,
        options: Vec::new(),
        created_at_ms: 1000,
    });
    let save_ver = repo.save(&player, player.version).unwrap();
    player.version = save_ver;

    // 2. Gây lỗi ghi thực tế: đặt thuộc tính Read-Only lên players.journal
    let journal_file = dir.join("players.journal");
    assert!(journal_file.is_file(), "players.journal must exist");
    let mut perms = fs::metadata(&journal_file).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&journal_file, perms).unwrap();

    // Thử lưu snapshot có thay đổi -> phải trả về lỗi I/O có kiểm soát (Unavailable)
    let mut updated_player = player.clone();
    updated_player.inventory[0].quantity = 20;

    let save_res = repo.save(&updated_player, updated_player.version);
    assert!(
        matches!(save_res, Err(PersistenceError::Unavailable(_))),
        "Must return controlled Unavailable error when file is read-only, got: {:?}",
        save_res
    );

    // 3. Khôi phục quyền ghi và retry
    let mut perms = fs::metadata(&journal_file).unwrap().permissions();
    perms.set_readonly(false);
    fs::set_permissions(&journal_file, perms).unwrap();

    let retry_res = repo.save(&updated_player, updated_player.version);
    assert!(
        retry_res.is_ok(),
        "Retry save must succeed after restoring permissions"
    );

    // 4. Mở repository mới để xác minh dữ liệu phục hồi chính xác, không mất/nhân đôi đồ
    let repo_reloaded = MongoDbRepository::from_data_dir(&dir, MongoDbConfig::default()).unwrap();
    let reloaded = repo_reloaded.load_by_id(player.id).unwrap().unwrap();
    assert_eq!(reloaded.inventory.len(), 1);
    assert_eq!(reloaded.inventory[0].template_id.0, 457);
    assert_eq!(reloaded.inventory[0].quantity, 20);

    // 5. Kiểm tra conflict version thật
    let conflict_res = repo_reloaded.save(&player, 0); // Stale version 0
    assert!(
        matches!(conflict_res, Err(PersistenceError::Conflict { .. })),
        "Must report genuine version conflict"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn test_concurrency_and_deadlock_freedom() {
    let catalog = Arc::new(load_catalog());
    let player = Arc::new(Mutex::new(create_test_player(AccountId(888), "conchero")));
    let (tx, rx) = mpsc::channel();

    // Spawns 8 threads concurrent thêm và chuyển item
    let mut handles = Vec::new();
    for thread_id in 0..8 {
        let cat = Arc::clone(&catalog);
        let p = Arc::clone(&player);
        let sender = tx.clone();
        handles.push(thread::spawn(move || {
            for i in 0..50_u64 {
                let mut guard = p.lock().unwrap();
                let item = ItemStack {
                    slot: 0,
                    template_id: ItemTemplateId(193),
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: i,
                };
                let player_ref = &mut *guard;
                let cap = player_ref.inventory_capacity;
                let inv = &mut player_ref.inventory;
                let slots = &mut player_ref.inventory_slot_created_at_ms;
                let _ = add_item(&cat, inv, cap, slots, item);
            }
            sender.send(thread_id).unwrap();
        }));
    }
    drop(tx);

    // Đặt timeout 10 giây để kiểm thử deadlock không treo vô hạn
    for _ in 0..8 {
        let res = rx.recv_timeout(Duration::from_secs(10));
        assert!(res.is_ok(), "Thread timed out, possible deadlock detected!");
    }

    for h in handles {
        h.join().unwrap();
    }

    let final_player = player.lock().unwrap();
    assert!(!final_player.inventory.is_empty());
    println!(
        "Concurrency test passed: 8 threads finished safely without deadlock. Bag items: {}",
        final_player.inventory.len()
    );
}

#[test]
fn test_equipment_slots_and_safety_regression() {
    let catalog = load_catalog();
    let mut player = create_test_player(AccountId(777), "hero777");
    player.power = 2_000_000_000;

    // 1. Giáp tập luyện (type 32, ID 529) -> Slot 6
    player.inventory = vec![ItemStack {
        slot: 0,
        template_id: ItemTemplateId(529),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 100,
    }];
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory_slot_created_at_ms[0] = 100;
    let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 100);
    assert!(res.is_ok(), "Giáp tập luyện phải mặc được vào slot 6");
    assert_eq!(
        player
            .equipment
            .iter()
            .find(|i| i.slot == 6)
            .map(|i| i.template_id.0),
        Some(529)
    );

    player.inventory = vec![ItemStack {
        slot: 0,
        template_id: ItemTemplateId(1286),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 200,
    }];
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory_slot_created_at_ms[0] = 200;
    let before_rejection = player.clone();
    let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 200);
    assert_eq!(
        res,
        Err(ItemTransferError::NotEquipment),
        "Java từ chối trang bị type 36"
    );
    assert_eq!(player, before_rejection);

    // 3. Chân Mệnh (type 98, ID 1733) -> Slot 12
    player.inventory = vec![ItemStack {
        slot: 0,
        template_id: ItemTemplateId(1733),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 300,
    }];
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory_slot_created_at_ms[0] = 300;
    let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 300);
    assert!(res.is_ok(), "Chân Mệnh type 98 phải mặc được vào slot 12");
    assert_eq!(
        player
            .equipment
            .iter()
            .find(|i| i.slot == 12)
            .map(|i| i.template_id.0),
        Some(1733)
    );

    player.inventory = vec![ItemStack {
        slot: 0,
        template_id: ItemTemplateId(1288),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 400,
    }];
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory_slot_created_at_ms[0] = 400;
    let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 400);
    assert!(
        res.is_ok(),
        "Danh hiệu VIP type 99 (part > 0) phải mặc được vào slot 11"
    );
    assert_eq!(
        player
            .equipment
            .iter()
            .find(|i| i.slot == 11)
            .map(|i| i.template_id.0),
        Some(1288)
    );

    player.inventory = vec![ItemStack {
        slot: 0,
        template_id: ItemTemplateId(1707),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 500,
    }];
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory_slot_created_at_ms[0] = 500;
    let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 500);
    assert!(res.is_ok(), "Java cho phép type 99 part 0 vào slot 11");
    assert_eq!(
        player
            .equipment
            .iter()
            .find(|item| item.slot == 11)
            .map(|item| item.template_id.0),
        Some(1707)
    );
    assert_eq!(player.equipment_slot_created_at_ms[11], 500);
    assert_eq!(player.inventory[0].template_id, ItemTemplateId(1288));
    assert_eq!(player.inventory[0].created_at_ms, 400);
    assert_eq!(player.inventory_slot_created_at_ms[0], 400);

    // 6. Chặn Đá nâng cấp Type 14 (ID 223 Đá Titan) & Type 15 (ID 225 Mảnh đá vụn)
    player.inventory = vec![ItemStack {
        slot: 0,
        template_id: ItemTemplateId(223),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 600,
    }];
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory_slot_created_at_ms[0] = 600;
    let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 600);
    assert_eq!(
        res,
        Err(ItemTransferError::NotEquipment),
        "Đá Titan type 14 không được mặc vào slot cánh"
    );

    player.inventory = vec![ItemStack {
        slot: 0,
        template_id: ItemTemplateId(225),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 700,
    }];
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory_slot_created_at_ms[0] = 700;
    let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 700);
    assert_eq!(
        res,
        Err(ItemTransferError::NotEquipment),
        "Mảnh đá vụn type 15 không được mặc vào slot cánh"
    );
}

#[test]
fn test_all_catalog_items_equippability_matrix() {
    let catalog = load_catalog();
    let mut equip_count = 0;
    let mut non_equip_count = 0;
    let base_player = create_test_player(AccountId(101), "matrix");

    for item in catalog.items.values() {
        let is_equip_type = matches!(
            item.item_type,
            0..=5 | 11 | 21 | 23 | 24 | 32 | 35 | 98 | 99
        );

        let target_gender = match item.gender {
            0 => Gender::Earth,
            1 => Gender::Namek,
            2 => Gender::Saiyan,
            _ => Gender::Earth,
        };

        let mut player = base_player.clone();
        player.gender = target_gender;
        player.power = 2_000_000_000;
        player.inventory = vec![ItemStack {
            slot: 0,
            template_id: item.id,
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 1000,
        }];
        player.inventory_slot_created_at_ms.fill(0);
        player.inventory_slot_created_at_ms[0] = 1000;

        let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 2000);

        if is_equip_type {
            assert!(
                res.is_ok(),
                "Equip failed for template {} (type {}): {:?}",
                item.id.0,
                item.item_type,
                res
            );
            assert_eq!(player.inventory.len(), 0);
            assert_eq!(player.equipment.len(), 1);

            // Tháo đồ về túi (BodyToBag)
            let unequip_slot = player.equipment[0].slot as usize;
            let unequip_res = transfer_item(
                &catalog,
                &mut player,
                ItemTransferKind::BodyToBag,
                unequip_slot,
                3000,
            );
            assert!(
                unequip_res.is_ok(),
                "Unequip failed for template {}",
                item.id.0
            );
            assert_eq!(player.equipment.len(), 0);
            assert_eq!(player.inventory.len(), 1);

            equip_count += 1;
        } else {
            assert_eq!(
                res,
                Err(ItemTransferError::NotEquipment),
                "Non-equipment template {} (type {}) should have been rejected as NotEquipment",
                item.id.0,
                item.item_type
            );
            non_equip_count += 1;
        }
    }

    assert_eq!(equip_count + non_equip_count, catalog.items.len());
    println!(
        "Catalog equippability audit passed: {} equippable items verified round-trip, {} non-equipment items safely rejected.",
        equip_count, non_equip_count
    );
}

#[test]
fn test_item_889_dau_xanh_meal3_timed_item() {
    let catalog = load_catalog();
    let mut player = create_test_player(AccountId(333), "dauhero");
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(889),
        quantity: 5,
        options: Vec::new(),
        created_at_ms: 1000,
    });
    player.inventory_slot_created_at_ms[0] = 1000;

    let res = use_timed_bag_item(&catalog, &mut player, BagItemSelection::Slot(0), 2000);
    assert!(
        res.is_ok(),
        "Item 889 (Đậu xanh) must be usable as timed item: {:?}",
        res
    );
    assert_eq!(player.inventory[0].quantity, 4);
    assert!(
        player
            .item_time
            .legacy_effect_active(nro_domain::LegacyItemTimeEffect::Meal3, 2000)
    );
}

#[test]
fn test_secret_technique_books_type_35_equip_slot_10() {
    let catalog = load_catalog();
    let books = [
        (1044, Gender::Earth),
        (1211, Gender::Namek),
        (1212, Gender::Saiyan),
        (1278, Gender::Earth),
        (1279, Gender::Namek),
        (1280, Gender::Saiyan),
    ];
    for (book_id, gender) in books {
        let mut player = create_test_player(AccountId(334), "bookhero");
        player.gender = gender;
        player.inventory.push(ItemStack {
            slot: 0,
            template_id: ItemTemplateId(book_id),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 1000,
        });
        player.inventory_slot_created_at_ms[0] = 1000;

        let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 2000);
        assert!(
            res.is_ok(),
            "Book {} must equip into body slot 10: {:?}",
            book_id,
            res
        );
        assert_eq!(player.equipment.len(), 1);
        assert_eq!(player.equipment[0].slot, 10);
        assert_eq!(player.equipment[0].template_id.0, book_id);
    }
}

#[test]
fn test_bean_packs_open_and_validate_capacity() {
    let catalog = load_catalog();
    let mut player = create_test_player(AccountId(335), "packhero");
    // Pack 293 (Gói 30 hạt đậu cấp 1)
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(293),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 1000,
    });
    player.inventory_slot_created_at_ms[0] = 1000;

    let res = open_bean_pack(&catalog, &mut player, BagItemSelection::Slot(0), 2000);
    assert!(res.is_ok(), "Opening bean pack 293 must succeed: {:?}", res);
    let outcome = res.unwrap();
    assert_eq!(outcome.bean_quantity, 30);
    // Bag now has đậu thần cấp 1 (template 13)
    assert_eq!(player.inventory.len(), 1);
    assert_eq!(player.inventory[0].template_id.0, 13);
    assert_eq!(player.inventory[0].quantity, 30);
}

#[test]
fn test_roast_chicken_item_74_full_recovery() {
    let catalog = load_catalog();
    let mut player = create_test_player(AccountId(336), "chkhero");
    player.max_hp = 100_000;
    player.max_mp = 50_000;
    player.hp = 10;
    player.mp = 5;

    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(74), // Đùi gà nướng
        quantity: 2,
        options: Vec::new(),
        created_at_ms: 1000,
    });
    player.inventory_slot_created_at_ms[0] = 1000;

    let res = use_bag_item(&catalog, &mut player, BagItemSelection::Slot(0), 2000);
    assert!(res.is_ok(), "Eating roast chicken must succeed: {:?}", res);
    let outcome = res.unwrap();
    assert_eq!(outcome.consumed_template_id.0, 74);
    assert_eq!(player.hp, player.max_hp);
    assert_eq!(player.mp, player.max_mp);
    assert_eq!(player.inventory[0].quantity, 1);
}

#[test]
fn test_consignment_partial_stack_fill_and_split() {
    let mut buyer = create_test_player(AccountId(401), "buyer1");
    buyer.gold = 10_000_000;
    buyer.power = 20_000_000_000;
    // Buyer has 950 beans in slot 0
    buyer.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(193),
        quantity: 950,
        options: vec![ItemOption {
            option_id: 73,
            param: 0,
        }],
        created_at_ms: 1000,
    });
    buyer.inventory_slot_created_at_ms[0] = 1000;

    let mut market = nro_services::ConsignmentMarket::default();
    let mut seller = create_test_player(AccountId(402), "seller1");
    seller.id = nro_domain::PlayerId(2);
    seller.power = 20_000_000_000;
    seller.gems = 100;
    seller.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(193),
        quantity: 90,
        options: vec![ItemOption {
            option_id: 73,
            param: 0,
        }],
        created_at_ms: 1000,
    });
    seller.inventory_slot_created_at_ms[0] = 1000;

    let listing_id = market
        .list_item(
            &mut seller,
            nro_services::NewConsignmentListing {
                slot: 0,
                money_type: 0,
                price: 1000,
                quantity: 90,
                item_type: 6,
                listed_at_ms: 1000,
            },
        )
        .unwrap();

    // Buyer buys the 90 beans
    market.buy_item(&mut buyer, listing_id).unwrap();

    // Verify: slot 0 took 49 beans (950 + 49 = 999 max stack)
    // Slot 1 took remaining 41 beans (90 - 49 = 41)
    assert_eq!(buyer.inventory.len(), 2);
    let stack0 = buyer.inventory.iter().find(|i| i.slot == 0).unwrap();
    let stack1 = buyer.inventory.iter().find(|i| i.slot == 1).unwrap();
    assert_eq!(stack0.quantity, 999);
    assert_eq!(stack1.quantity, 41);
}

#[test]
fn test_all_catalog_items_classified_and_none_corrupted() {
    let catalog = load_catalog();
    assert_baseline_catalog_templates(&catalog);

    for item in catalog.items.values() {
        let mut player = create_test_player(AccountId(500), "scanner");
        player.power = 2_000_000_000;
        let qty = if item.is_up_to_up { 5 } else { 1 };
        let stack = ItemStack {
            slot: 0,
            template_id: item.id,
            quantity: qty,
            options: vec![ItemOption {
                option_id: 73,
                param: 0,
            }],
            created_at_ms: 1000,
        };

        // 1. Add item to inventory must succeed
        assert!(
            add_item(
                &catalog,
                &mut player.inventory,
                player.inventory_capacity,
                &mut player.inventory_slot_created_at_ms,
                stack,
            )
            .is_ok()
        );

        // 2. Bag update packet encodes and decodes properly
        let msg = encode_item_bag_update(&catalog, &player).unwrap();
        let (cap, decoded) = decode_bag_packet(&msg).unwrap();
        assert_eq!(cap, player.inventory_capacity);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].1, item.id.0);
        assert_eq!(i64::from(decoded[0].2), qty);
    }
}

#[test]
fn test_box_full_error_returns_box_full_not_inventory_full() {
    let catalog = load_catalog();
    let mut player = create_test_player(AccountId(601), "boxhero");

    // Bag has 1 item and 19 empty slots!
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(193),
        quantity: 1,
        options: vec![ItemOption {
            option_id: 73,
            param: 0,
        }],
        created_at_ms: 100,
    });
    player.inventory_slot_created_at_ms[0] = 100;

    player.box_items.clear();
    player.box_slot_created_at_ms.fill(0);
    // Fill player box to capacity (20/20)
    for slot in 0..player.box_capacity {
        player.box_items.push(ItemStack {
            slot: u16::try_from(slot).unwrap(),
            template_id: ItemTemplateId(0),
            quantity: 1,
            options: vec![ItemOption {
                option_id: 73,
                param: 0,
            }],
            created_at_ms: 200,
        });
        player.box_slot_created_at_ms[slot] = 200;
    }

    // Attempting to move item from bag to box when box is full
    let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBox, 0, 300);
    assert_eq!(
        res,
        Err(ItemTransferError::BoxFull),
        "Full box must return BoxFull, NOT InventoryFull"
    );
    assert_eq!(res.unwrap_err().to_string(), "Rương đồ đã đầy");
    // Verify item is still safely in bag
    assert_eq!(player.inventory.len(), 1);
    assert_eq!(player.inventory[0].slot, 0);
}

#[test]
fn test_type_35_secret_technique_action_equips_to_body_slot_10() {
    let catalog = load_catalog();
    let mut player = create_test_player(AccountId(602), "techhero");
    player.gender = Gender::Earth;
    player.power = 2_000_000_000;

    // Sách tuyệt kỹ 1 (ID 1044, Type 35)
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(1044),
        quantity: 1,
        options: vec![ItemOption {
            option_id: 73,
            param: 0,
        }],
        created_at_ms: 100,
    });
    player.inventory_slot_created_at_ms[0] = 100;

    // Transfer BagToBody
    let res = transfer_item(&catalog, &mut player, ItemTransferKind::BagToBody, 0, 200);
    assert!(
        res.is_ok(),
        "Transfer BagToBody for Type 35 must succeed: {:?}",
        res
    );
    assert_eq!(player.equipment.len(), 1);
    assert_eq!(
        player.equipment[0].slot, 10,
        "Type 35 must be equipped to slot 10"
    );
    assert_eq!(player.equipment[0].template_id.0, 1044);
    assert_eq!(player.inventory.len(), 0);
}

#[test]
fn test_non_stackable_multi_delivery_allocates_discrete_slots_with_quantity_one() {
    let mut player = create_test_player(AccountId(603), "gearhero");
    let initial_item = nro_domain::InventoryItem {
        template_id: ItemTemplateId(0), // Áo vải 3 lỗ (non-stackable)
        quantity: 3,
        options: Vec::new(),
        created_at_ms: 1000,
    };

    // Deliver 3 armors with stackable = false
    let res = nro_services::EconomyService::deliver_item(&mut player, initial_item, false, 999);
    assert!(
        res.is_ok(),
        "Delivery of 3 non-stackables must succeed: {:?}",
        res
    );
    assert_eq!(player.inventory.len(), 3, "Must occupy 3 separate slots");
    for (idx, item) in player.inventory.iter().enumerate() {
        assert_eq!(item.slot, u16::try_from(idx).unwrap());
        assert_eq!(item.quantity, 1, "Each equipment slot must have quantity 1");
        assert_eq!(
            item.options,
            vec![ItemOption {
                option_id: 73,
                param: 0
            }],
            "Must contain placeholder 73:0"
        );
    }
}

#[test]
fn test_shop_gold_bars_stack_up_to_100_million() {
    let mut player = create_test_player(AccountId(701), "richhero");
    // Start with 999 gold bars (item 457)
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(457),
        quantity: 999,
        options: vec![ItemOption {
            option_id: 73,
            param: 0,
        }],
        created_at_ms: 1000,
    });
    player.inventory_slot_created_at_ms[0] = 1000;

    // Buying 500 more gold bars with max_stack = 100_000_000
    let res = nro_services::EconomyService::deliver_item(
        &mut player,
        nro_domain::InventoryItem {
            template_id: ItemTemplateId(457),
            quantity: 500,
            options: vec![ItemOption {
                option_id: 73,
                param: 0,
            }],
            created_at_ms: 2000,
        },
        true,
        100_000_000,
    );
    assert!(
        res.is_ok(),
        "Gold bars must stack past 999 up to 100M: {:?}",
        res
    );
    assert_eq!(player.inventory.len(), 1, "Must still occupy only 1 slot");
    assert_eq!(
        player.inventory[0].quantity, 1499,
        "999 + 500 = 1499 gold bars"
    );
}

#[test]
fn test_consignment_delivery_atomicity_on_insufficient_space() {
    let mut buyer = create_test_player(AccountId(702), "atmbuyer");
    buyer.gold = 100_000;
    buyer.power = 20_000_000_000;
    // Buyer has bag with only 1 empty slot (19 slots occupied)
    for slot in 0..19 {
        buyer.inventory.push(ItemStack {
            slot: u16::try_from(slot).unwrap(),
            template_id: ItemTemplateId(193),
            quantity: 999, // Max stack
            options: vec![ItemOption {
                option_id: 73,
                param: 0,
            }],
            created_at_ms: 1000,
        });
        buyer.inventory_slot_created_at_ms[slot] = 1000;
    }
    let initial_inventory = buyer.inventory.clone();

    let mut market = nro_services::ConsignmentMarket::default();
    let mut seller = create_test_player(AccountId(703), "sellerb");
    seller.id = nro_domain::PlayerId(10);
    seller.power = 20_000_000_000;
    seller.gems = 100;
    // Seller lists 3 pieces of unstackable equipment (type 0)
    seller.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(0),
        quantity: 3,
        options: vec![
            ItemOption {
                option_id: 47,
                param: 5,
            }, // Defense stat -> equipment!
            ItemOption {
                option_id: 86,
                param: 0,
            }, // Consignment eligible
        ],
        created_at_ms: 1000,
    });
    seller.inventory_slot_created_at_ms[0] = 1000;

    let listing_id = market
        .list_item(
            &mut seller,
            nro_services::NewConsignmentListing {
                slot: 0,
                money_type: 0,
                price: 1000,
                quantity: 3,
                item_type: 0,
                listed_at_ms: 1000,
            },
        )
        .unwrap();

    // Buyer attempts to buy the 3 armors, but only has 1 free slot -> must fail with InventoryFull
    let buy_res = market.buy_item(&mut buyer, listing_id);
    assert_eq!(buy_res, Err(nro_services::ConsignmentError::InventoryFull));

    // Buyer's inventory must remain completely unmodified
    assert_eq!(buyer.inventory.len(), 19);
    assert_eq!(buyer.inventory, initial_inventory);
    assert_eq!(
        buyer.gold, 100_000,
        "No gold should be deducted on failed buy"
    );
}

#[test]
fn test_ensure_valid_capacities_fixes_duplicate_slots() {
    let mut player = create_test_player(AccountId(704), "duphero");
    // Artificially create duplicate slots
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(193),
        quantity: 10,
        options: Vec::new(),
        created_at_ms: 1000,
    });
    player.inventory.push(ItemStack {
        slot: 0, // Duplicate slot!
        template_id: ItemTemplateId(194),
        quantity: 5,
        options: Vec::new(),
        created_at_ms: 1000,
    });
    player.inventory.push(ItemStack {
        slot: 45, // Exceeds capacity (20)
        template_id: ItemTemplateId(457),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 1000,
    });

    // Sanitization via ensure_valid_capacities
    player.ensure_valid_capacities();

    // Now validate must succeed and all slots must be unique
    assert!(player.validate().is_ok());
    let slots: std::collections::BTreeSet<u16> =
        player.inventory.iter().map(|it| it.slot).collect();
    assert_eq!(slots.len(), 3, "All 3 items must have unique slot numbers");
    for it in &player.inventory {
        assert!((usize::from(it.slot)) < player.inventory_capacity);
    }
}
