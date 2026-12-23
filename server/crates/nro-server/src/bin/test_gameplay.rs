//! Tool Test Tính Năng Gameplay Tự Động - Ngoc Rong Chill Rust Server
//! Chạy kiểm tra: Ăn đùi gà nướng, Thu hoạch đậu thần, Trang bị đệ tử/Cải trang, Thứ tự tiền tệ...

use nro_data::{GameCatalog, ItemTemplate};
use nro_domain::{
    AccountId, Gender, ItemStack, ItemTemplateId, MagicTreeState, PetSnapshot, PlayerSnapshot,
    Position,
};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use nro_services::{
    ItemTransferKind, MapItemPlayerUpdate, deliver_map_item, encode_currency, encode_player_data,
    harvest_magic_tree, transfer_item,
};
use nro_world::MapItem;
use std::process::ExitCode;

fn print_header(title: &str) {
    println!("\n============================================================");
    println!("  {title}");
    println!("============================================================");
}

fn print_pass(name: &str, details: &str) {
    println!("  [\x1b[32mPASS\x1b[0m] {name}: {details}");
}

fn print_fail(name: &str, details: &str) {
    println!("  [\x1b[31mFAIL\x1b[0m] {name}: {details}");
}

fn setup_test_catalog() -> GameCatalog {
    let mut catalog = GameCatalog::default();
    // Item 74: Đùi gà nướng
    catalog.items.insert(
        ItemTemplateId(74),
        ItemTemplate {
            id: ItemTemplateId(74),
            name: "Đùi gà nướng".to_string(),
            item_type: 74,
            gender: 3,
            description: "Hồi phục 100% HP, MP".to_string(),
            level: 0,
            power_required: 0,
            icon_id: 74,
            part: -1,
            is_up_to_up: false,
            gold: 0,
            gems: 0,
            head: -1,
            body: -1,
            leg: -1,
        },
    );
    // Item 13: Đậu thần cấp 1
    catalog.items.insert(
        ItemTemplateId(13),
        ItemTemplate {
            id: ItemTemplateId(13),
            name: "Đậu thần cấp 1".to_string(),
            item_type: 6,
            gender: 3,
            description: "Hồi phục HP và KI".to_string(),
            level: 1,
            power_required: 0,
            icon_id: 13,
            part: -1,
            is_up_to_up: false,
            gold: 0,
            gems: 0,
            head: -1,
            body: -1,
            leg: -1,
        },
    );
    // Item 0: Áo vải
    catalog.items.insert(
        ItemTemplateId(0),
        ItemTemplate {
            id: ItemTemplateId(0),
            name: "Áo vải thô".to_string(),
            item_type: 0,
            gender: 0,
            description: "Áo vải cơ bản".to_string(),
            level: 1,
            power_required: 1000,
            icon_id: 1,
            part: 1,
            is_up_to_up: false,
            gold: 0,
            gems: 0,
            head: -1,
            body: 1,
            leg: -1,
        },
    );
    // Item 500: Cải trang đặc biệt (Type 5 - Disguise / Costume)
    catalog.items.insert(
        ItemTemplateId(500),
        ItemTemplate {
            id: ItemTemplateId(500),
            name: "Cải trang Yardrat".to_string(),
            item_type: 5,
            gender: 3,
            description: "Cải trang đặc biệt".to_string(),
            level: 1,
            power_required: 1000,
            icon_id: 500,
            part: -1,
            is_up_to_up: false,
            gold: 0,
            gems: 0,
            head: 501,
            body: 502,
            leg: 503,
        },
    );
    catalog
}

fn create_test_player(account_id: i64, name: &str) -> PlayerSnapshot {
    let repo = MemoryPlayerRepository::new();
    repo.create(&NewPlayer {
        account_id: AccountId(account_id),
        name: name.to_string(),
        gender: Gender::Earth,
        head: 0,
    })
    .unwrap();
    let mut p = repo
        .load_by_account(AccountId(account_id))
        .unwrap()
        .unwrap();
    p.id = nro_domain::PlayerId(account_id);
    p
}

/// 1. Test tính năng ăn đùi gà nướng ở nhà (Map 21, 22, 23 - Item 74)
fn test_eat_chicken(catalog: &GameCatalog) -> bool {
    let mut player = create_test_player(1, "testerone");
    player.map_id = nro_domain::MapId(21); // Nhà Gôhan
    player.hp = 10;
    player.max_hp = 1000;
    player.mp = 5;
    player.max_mp = 500;

    let now_ms = 1_000_000;
    let chicken = MapItem {
        id: 1,
        template_id: ItemTemplateId(74),
        template_name: catalog.items[&ItemTemplateId(74)].name.clone(),
        item_type: 74,
        quantity: 1,
        position: Position { x: 0, y: 0 },
        owner: None,
        clan_id: None,
        options: Vec::new(),
        created_at_ms: now_ms,
    };
    let outcome = deliver_map_item(catalog, &mut player, &chicken, now_ms);

    match outcome {
        Ok(res) => {
            let hp_full = player.hp == player.max_hp;
            let mp_full = player.mp == player.max_mp;
            let is_chicken = res.player_update == MapItemPlayerUpdate::Vitals;

            if hp_full && mp_full && is_chicken {
                print_pass(
                    "Ăn đùi gà nướng (Map 21)",
                    &format!(
                        "HP: {}/{}, MP: {}/{}, is_chicken={}",
                        player.hp, player.max_hp, player.mp, player.max_mp, is_chicken
                    ),
                );
                true
            } else {
                print_fail(
                    "Ăn đùi gà nướng",
                    &format!(
                        "HP ({}/{}) hoặc MP ({}/{}) chưa hồi phục 100%",
                        player.hp, player.max_hp, player.mp, player.max_mp
                    ),
                );
                false
            }
        }
        Err(e) => {
            print_fail("Ăn đùi gà nướng", &format!("Lỗi: {e:?}"));
            false
        }
    }
}

/// 2. Test tính năng thu hoạch cây đậu thần (Magic Tree Harvest)
fn test_magic_tree(catalog: &GameCatalog) -> bool {
    let mut player = create_test_player(2, "testertwo");
    player.magic_tree = MagicTreeState {
        level: 1,
        current_peas: 5,
        is_upgrading: false,
        last_harvest_at_ms: 0,
        last_upgrade_at_ms: 0,
    };
    player.inventory.clear();

    let now_ms = 1_000_000;
    let outcome = harvest_magic_tree(catalog, &mut player, now_ms);

    match outcome {
        Ok(result) => {
            let harvested_qty = result.delivered;
            let tree_empty = player.magic_tree.current_peas == 0;
            let bag_has_peas = player
                .inventory
                .iter()
                .any(|item| item.template_id.0 == 13 && item.quantity == 5);

            if harvested_qty == 5 && tree_empty && bag_has_peas {
                print_pass(
                    "Thu hoạch cây đậu thần",
                    &format!(
                        "Thu hoạch thành công {} hạt đậu cấp {}, cây đậu còn {} hạt",
                        harvested_qty, player.magic_tree.level, player.magic_tree.current_peas
                    ),
                );
                true
            } else {
                print_fail(
                    "Thu hoạch cây đậu thần",
                    &format!(
                        "Kết quả không khớp: delivered={}, tree_peas={}",
                        harvested_qty, player.magic_tree.current_peas
                    ),
                );
                false
            }
        }
        Err(e) => {
            print_fail("Thu hoạch cây đậu thần", &format!("Lỗi: {e:?}"));
            false
        }
    }
}

/// 3. Test trang bị đệ tử & Cải trang
fn test_pet_equipment_and_disguise(catalog: &GameCatalog) -> bool {
    let mut player = create_test_player(3, "testthree");
    let pet = PetSnapshot {
        type_pet: 0,
        gender: 0,
        name: "Disciple".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: 0,
        limit_power: 0,
        power: 100_000,
        potential: 0,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: 100,
        base_mp: 100,
        base_damage: 10,
        base_defense: 0,
        base_critical: 0,
        point_state: nro_domain::PointCalculationState::default(),
        hp: 100,
        mp: 100,
        equipment: Vec::new(),
        equipment_capacity: 13,
        equipment_slot_created_at_ms: vec![0; 13],
        skills: Vec::new(),
    };
    player.pet = Some(pet);

    // Thêm Áo vải thô (Item 0, power_req 1000) vào túi đồ
    player.inventory.clear();
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(0),
        quantity: 1,
        created_at_ms: 100,
        options: vec![],
    });
    player.inventory_slot_created_at_ms[0] = 100;

    // Thêm Cải trang Yardrat (Item 500) vào túi đồ
    player.inventory.push(ItemStack {
        slot: 1,
        template_id: ItemTemplateId(500),
        quantity: 1,
        created_at_ms: 100,
        options: vec![],
    });
    player.inventory_slot_created_at_ms[1] = 100;

    // Mặc áo vải cho đệ tử
    let wear_cloth = transfer_item(
        catalog,
        &mut player,
        ItemTransferKind::BagToPetBody,
        0,
        1000,
    );
    let pet_wears_cloth = wear_cloth.is_ok()
        && player
            .pet
            .as_ref()
            .unwrap()
            .equipment
            .iter()
            .any(|item| item.template_id.0 == 0);

    // Mặc cải trang cho đệ tử (Slot 5)
    let wear_costume = transfer_item(
        catalog,
        &mut player,
        ItemTransferKind::BagToPetBody,
        1,
        1000,
    );
    let pet_wears_costume = wear_costume.is_ok()
        && player
            .pet
            .as_ref()
            .unwrap()
            .equipment
            .iter()
            .any(|item| item.template_id.0 == 500);

    if pet_wears_cloth && pet_wears_costume {
        print_pass(
            "Trang bị đệ tử & Cải trang",
            "Đệ tử mặc trang bị thành công (không bị chặn vô lý), mặc Cải trang slot 5 thành công",
        );
        true
    } else {
        print_fail(
            "Trang bị đệ tử & Cải trang",
            &format!("Cloth result: {wear_cloth:?}, Costume result: {wear_costume:?}"),
        );
        false
    }
}

/// 4. Test thứ tự tiền tệ (Gems / Ngọc xanh trước, Ruby / Hồng ngọc sau)
fn test_currency_protocol_order(catalog: &GameCatalog) -> bool {
    let mut player = create_test_player(4, "testerfour");
    player.gold = 50_000_000;
    player.gems = 1234; // Kim cương / Ngọc xanh
    player.ruby = 5678; // Hồng ngọc

    // Kiểm tra encode_currency (Packet Command 6)
    let currency_packet = encode_currency(&player, 231);
    let mut reader = currency_packet.reader();
    let read_gold = reader.read_i64().unwrap_or(-1);
    let read_gems = reader.read_i32().unwrap_or(-1);
    let read_ruby = reader.read_i32().unwrap_or(-1);

    // Kiểm tra encode_player_data (Packet Command -42 / Login Player State)
    let me_packet = encode_player_data(catalog, &player, 231).unwrap();
    let mut me_reader = me_packet.reader();
    let _marker = me_reader.read_u8().unwrap_or(0);
    let _id = me_reader.read_i32().unwrap_or(-1);
    let _task = me_reader.read_u8().unwrap_or(0);
    let _gender = me_reader.read_i8().unwrap_or(0);
    let _head = me_reader.read_i16().unwrap_or(0);
    let _name = me_reader.read_utf().unwrap_or_default();
    let _speed = me_reader.read_u8().unwrap_or(0);
    let _type_pk = me_reader.read_u8().unwrap_or(0);
    let _power = me_reader.read_i64().unwrap_or(0);
    let _hp = me_reader.read_i16().unwrap_or(0);
    let _mp = me_reader.read_i16().unwrap_or(0);
    let _gender_again = me_reader.read_i8().unwrap_or(0);
    let skill_count = me_reader.read_u8().unwrap_or(0);
    for _ in 0..skill_count {
        let _ = me_reader.read_i16();
    }
    let me_gold = me_reader.read_i64().unwrap_or(-1);
    let me_ruby = me_reader.read_i32().unwrap_or(-1);
    let me_gems = me_reader.read_i32().unwrap_or(-1);

    let currency_ok = read_gold == 50_000_000 && read_gems == 1234 && read_ruby == 5678;
    let me_ok = me_gold == 50_000_000 && me_gems == 1234 && me_ruby == 5678;

    if currency_ok && me_ok {
        print_pass(
            "Thứ tự tiền tệ (Gems & Ruby)",
            &format!(
                "Packet 6 & -42 ghi đúng: Gold={read_gold}, Ngọc xanh(Gems)={read_gems}, Hồng ngọc(Ruby)={read_ruby}"
            ),
        );
        true
    } else {
        print_fail(
            "Thứ tự tiền tệ",
            &format!(
                "Sai thứ tự: Cmd 6 (Gems={read_gems}, Ruby={read_ruby}), Cmd -42 (Gems={me_gems}, Ruby={me_ruby})"
            ),
        );
        false
    }
}

/// 5. Test tính năng giao dịch giữa người chơi (Player Trade)
fn test_trade_system(catalog: &GameCatalog) -> bool {
    let mut left = create_test_player(10, "tradeleft");
    let mut right = create_test_player(11, "traderight");
    left.gold = 100_000_000;
    right.gold = 50_000_000;

    left.inventory.clear();
    left.inventory_slot_created_at_ms.fill(0);
    left.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(0),
        quantity: 1,
        created_at_ms: 100,
        options: vec![nro_domain::ItemOption {
            option_id: 47,
            param: 10,
        }],
    });
    left.inventory_slot_created_at_ms[0] = 100;

    right.inventory.clear();
    right.inventory_slot_created_at_ms.fill(0);
    right.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(74),
        quantity: 5,
        created_at_ms: 200,
        options: vec![],
    });
    right.inventory_slot_created_at_ms[0] = 200;

    let left_offer = nro_services::TradeOffer {
        gold: 10_000_000,
        items: vec![nro_services::prepare_trade_item(catalog, &left, 0, 1).unwrap()],
    };

    let right_offer = nro_services::TradeOffer {
        gold: 5_000_000,
        items: vec![nro_services::prepare_trade_item(catalog, &right, 0, 2).unwrap()],
    };

    let trade_result = nro_services::execute_player_trade(
        catalog,
        &mut left,
        &left_offer,
        &mut right,
        &right_offer,
    );

    match trade_result {
        Ok(()) => {
            let left_gold_ok = left.gold == 95_000_000;
            let right_gold_ok = right.gold == 55_000_000;
            let left_got_chicken = left
                .inventory
                .iter()
                .any(|it| it.template_id == ItemTemplateId(74) && it.quantity == 2);
            let right_got_cloth = right
                .inventory
                .iter()
                .any(|it| it.template_id == ItemTemplateId(0) && it.quantity == 1);
            let right_chicken_remained = right
                .inventory
                .iter()
                .any(|it| it.template_id == ItemTemplateId(74) && it.quantity == 3);

            if left_gold_ok
                && right_gold_ok
                && left_got_chicken
                && right_got_cloth
                && right_chicken_remained
            {
                print_pass(
                    "Giao dịch người chơi (Player Trade)",
                    "Hoán đổi thành công: A (Vàng: 95M, nhận 2 gà), B (Vàng: 55M, nhận 1 áo, còn 3 gà)",
                );
                true
            } else {
                print_fail(
                    "Giao dịch người chơi",
                    "Dữ liệu vàng hoặc vật phẩm sau giao dịch không khớp",
                );
                false
            }
        }
        Err(e) => {
            print_fail(
                "Giao dịch người chơi",
                &format!("Lỗi thực thi giao dịch: {e:?}"),
            );
            false
        }
    }
}

fn main() -> ExitCode {
    println!("\x1b[1;36m============================================================");
    println!("     NGỌC RỒNG CHILL - RUST GAMEPLAY FEATURE TEST SUITE    ");
    println!("============================================================\x1b[0m");

    let catalog = setup_test_catalog();
    let mut total_passed = 0;
    let total_tests = 5;

    print_header("1. KIỂM TRA ĐÙI GÀ NƯỚNG Ở NHÀ (MAP 21, 22, 23)");
    if test_eat_chicken(&catalog) {
        total_passed += 1;
    }

    print_header("2. KIỂM TRA THU HOẠCH CÂY ĐẬU THẦN (MAGIC TREE)");
    if test_magic_tree(&catalog) {
        total_passed += 1;
    }

    print_header("3. KIỂM TRA TRANG BỊ ĐỆ TỬ & CẢI TRANG");
    if test_pet_equipment_and_disguise(&catalog) {
        total_passed += 1;
    }

    print_header("4. KIỂM TRA GIAO THỨC TIỀN TỆ (NGỌC XANH & HỒNG NGỌC)");
    if test_currency_protocol_order(&catalog) {
        total_passed += 1;
    }

    print_header("5. KIỂM TRA TÍNH NĂNG GIAO DỊCH (PLAYER TRADE)");
    if test_trade_system(&catalog) {
        total_passed += 1;
    }
    print_header("TỔNG KẾT KIỂM TRA");
    if total_passed == total_tests {
        println!(
            "\x1b[1;32m  >>> KẾT QUẢ: 100% CÁC TÍNH NĂNG HOẠT ĐỘNG HOÀN HẢO! ({total_passed}/{total_tests}) <<<\x1b[0m\n"
        );
        ExitCode::SUCCESS
    } else {
        println!(
            "\x1b[1;31m  >>> KẾT QUẢ: CÓ TÍNH NĂNG BỊ LỖI! ({total_passed}/{total_tests}) <<<\x1b[0m\n"
        );
        ExitCode::FAILURE
    }
}
