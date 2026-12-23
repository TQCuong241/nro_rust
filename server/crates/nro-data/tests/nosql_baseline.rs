use nro_data::GameCatalog;
use nro_domain::{ItemTemplateId, MapId, MobTemplateId, NpcTemplateId};
use std::path::PathBuf;

fn current_catalog() -> Option<GameCatalog> {
    let configured_directory = std::env::var_os("NRO_TEST_DATA_DIR").map(PathBuf::from);
    let data_directory = configured_directory
        .clone()
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    if !data_directory.is_dir() {
        assert!(
            configured_directory.is_none(),
            "NRO_TEST_DATA_DIR does not point to a directory: {}",
            data_directory.display()
        );
        eprintln!(
            "skipping NoSQL baseline: {} is not present; set NRO_TEST_DATA_DIR to run it",
            data_directory.display()
        );
        return None;
    }
    Some(
        GameCatalog::from_nosql_dir(&data_directory).unwrap_or_else(|error| {
            panic!(
                "failed to load NoSQL baseline from {}: {error}",
                data_directory.display()
            )
        }),
    )
}

#[test]
fn current_nosql_catalog_has_stable_template_inventory() {
    let Some(catalog) = current_catalog() else {
        return;
    };
    let summary = catalog.summary();

    assert_eq!(summary.items, 1_763);
    assert_eq!(summary.shops, 23);
    assert_eq!(summary.shop_tabs, 50);
    assert_eq!(summary.shop_offers, 1_130);
    assert_eq!(summary.item_options, 255);
    assert_eq!(summary.head_frame_sets, 30);
    assert_eq!(summary.background_items, 456);
    assert_eq!(summary.captions, 21);
    assert_eq!(summary.skills, 27);
    assert_eq!(summary.skill_levels, 198);
    assert_eq!(summary.mobs, 117);
    assert_eq!(summary.npcs, 111);
    assert_eq!(summary.maps, 183);
    assert_eq!(summary.tasks, 33);
    assert_eq!(summary.task_subs, 142);
    assert_eq!(summary.static_tables, 25);
    assert_eq!(summary.static_rows, 6_475);
    assert_eq!(summary.extended_typed_groups, 16);
    assert_eq!(summary.extended_typed_rows, 3_313);
    assert_eq!(summary.fnv1a64, 15_927_752_602_107_617_992);

    assert_eq!(catalog.items[&ItemTemplateId(0)].name, "Áo vải 3 lỗ");
    assert_eq!(catalog.items[&ItemTemplateId(0)].body, 14);
    assert_eq!(catalog.items[&ItemTemplateId(0)].gold, 0);
    let mut one_level_skill_books = catalog
        .items
        .values()
        .filter(|item| item.item_type == 37)
        .map(|item| item.id)
        .collect::<Vec<_>>();
    one_level_skill_books.sort_unstable();
    assert_eq!(
        one_level_skill_books,
        (1319..=1343).map(ItemTemplateId).collect::<Vec<_>>()
    );
    assert!(one_level_skill_books.iter().all(|id| {
        let item = &catalog.items[id];
        item.level == 1 && item.part >= 0
    }));
    assert_eq!(catalog.shops[&1].tag_name, "BUNMA");
    assert_eq!(catalog.shops[&1].tabs.len(), 3);
    assert_eq!(catalog.shops[&1].tabs[0].name, "Áo\nQuần");
    assert_eq!(
        catalog.shops[&1].tabs[0].offers[0].item_id,
        ItemTemplateId(0)
    );
    assert_eq!(catalog.shops[&1].tabs[0].offers[0].options[0].option_id, 47);
    assert_eq!(catalog.mobs[&MobTemplateId(0)].name, "Mộc nhân");
    assert_eq!(catalog.mobs[&MobTemplateId(0)].dart_type, 25);
    assert_eq!(catalog.mobs[&MobTemplateId(0)].damage_percent, 5);
    assert_eq!(catalog.mobs[&MobTemplateId(0)].potential_percent, 50);
    assert_eq!(catalog.npcs[&NpcTemplateId(0)].name, "Ông Gôhan");
    assert_eq!(catalog.npcs[&NpcTemplateId(0)].avatar, 349);
    assert_eq!(catalog.maps[&MapId(0)].name, "Làng Aru");
    assert_eq!(catalog.maps[&MapId(0)].mob_spawns.len(), 3);
    assert_eq!(catalog.maps[&MapId(0)].mob_spawns[0].max_hp, 100);
    assert_eq!(catalog.maps[&MapId(0)].mob_spawns[0].position.x, 900);
    assert_eq!(catalog.maps[&MapId(0)].waypoints.len(), 3);
    assert_eq!(catalog.maps[&MapId(0)].waypoints[0].min_x, 1_224);
    assert_eq!(catalog.maps[&MapId(0)].waypoints[0].target_map_id, MapId(1));
    assert_eq!(catalog.maps[&MapId(0)].npc_spawns.len(), 7);
    assert_eq!(
        catalog.maps[&MapId(0)].npc_spawns[0].template_id,
        NpcTemplateId(7)
    );
    assert_eq!(catalog.maps[&MapId(0)].npc_spawns[0].position.x, 228);
    assert_eq!(catalog.maps[&MapId(0)].effects.len(), 8);
    assert_eq!(catalog.maps[&MapId(0)].effects[0].key, "eff");
    assert_eq!(catalog.maps[&MapId(0)].effects[0].value, "0.2.174.437");
    assert_eq!(catalog.tasks[&3].name, "Nhiệm vụ sao băng");
    assert_eq!(catalog.tasks[&3].sub_tasks.len(), 3);
    assert_eq!(
        catalog.tasks[&3].sub_tasks[1].name,
        "Đi khám phá vật thể lạ"
    );
    assert_eq!(catalog.tasks[&3].sub_tasks[1].map_id, -4);
    assert_eq!(catalog.captions.len(), 21);
    assert_eq!(catalog.captions[0].power, 1_000);
    assert_eq!(
        catalog.caption_powers,
        catalog
            .captions
            .iter()
            .map(|caption| caption.power)
            .collect::<Vec<_>>()
    );
    assert_ne!(
        catalog.captions[9].text_for_gender(0),
        catalog.captions[9].text_for_gender(2)
    );
    assert_eq!(catalog.image_frame_counts["aura_0_0"], 4);
}

#[test]
fn current_nosql_catalog_has_stable_extended_inventory() {
    let Some(catalog) = current_catalog() else {
        return;
    };
    // Extended legacy tables are decoded once at bootstrap instead of being
    // reparsed by NPC, clan, radar or reward services at request time.
    assert_eq!(catalog.achievements.len(), 20);
    assert_eq!(catalog.achievements[&1].max_count, 340_000);
    assert_eq!(catalog.clan_tasks.len(), 59);
    assert_eq!(catalog.side_tasks.len(), 59);
    assert_eq!(catalog.intrinsics.len(), 26);
    assert_eq!(catalog.intrinsics[&24].gender, 3);
    assert_eq!(catalog.radars.len(), 18);
    assert_eq!(catalog.radars[&828].mob_id, 1);
    assert_eq!(catalog.events.len(), 1);
    assert_eq!(catalog.events[&1].name, "international_womens_day");
    assert_eq!(catalog.flag_bags.len(), 135);
    assert_eq!(catalog.flag_bags[&0].gold, 10_000);
    assert_eq!(catalog.head_avatars.len(), 437);
    assert_eq!(catalog.head_avatars[&0], 516);
    assert_eq!(catalog.parts.len(), 2_189);
    assert_eq!(catalog.parts[&0].part_type, 0);
    assert_eq!(catalog.option_definitions.len(), 280);
    assert!(catalog.option_definitions.contains_key(&0));
    assert_eq!(catalog.item_types.len(), 45);
    assert_eq!(catalog.item_types[&1].index_body, 1);
    assert_eq!(catalog.shop_sell_types.len(), 3);
    assert_eq!(catalog.shop_sell_types[&1].name, "Ngọc");
    assert_eq!(catalog.moc_nap.len(), 14);
    assert_eq!(catalog.moc_nap[&1].info, "moc nap");
    assert_eq!(catalog.moc_nap_top.len(), 10);
    assert_eq!(catalog.moc_nap_top[&1].info, "TopNap");
    assert_eq!(catalog.moc_suc_manh.len(), 7);
    assert_eq!(catalog.moc_suc_manh[&1].info, "mocsucmanh");
    assert_eq!(catalog.moc_suc_manh_top.len(), 10);
    assert_eq!(catalog.moc_suc_manh_top[&1].info, "TopSucManh");
}
