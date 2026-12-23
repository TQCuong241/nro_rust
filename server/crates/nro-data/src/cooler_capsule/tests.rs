use super::*;
use crate::{ItemTemplate, MapTemplate, NpcTemplate};

fn fixture() -> GameCatalog {
    let mut catalog = GameCatalog::default();
    for (id, item_type) in [(379, 29), (380, 27)] {
        catalog.items.insert(
            ItemTemplateId(id),
            ItemTemplate {
                id: ItemTemplateId(id),
                name: format!("item {id}"),
                item_type,
                gender: 3,
                description: String::new(),
                level: 1,
                power_required: 0,
                icon_id: id,
                part: -1,
                is_up_to_up: true,
                gold: 0,
                gems: 0,
                head: -1,
                body: -1,
                leg: -1,
            },
        );
    }
    catalog.npcs.insert(
        NpcTemplateId(37),
        NpcTemplate {
            id: NpcTemplateId(37),
            name: "Bunma".to_owned(),
            head: 267,
            body: 268,
            leg: 269,
            avatar: 2752,
        },
    );
    for id in [109, 110] {
        catalog.maps.insert(
            nro_domain::MapId(id),
            MapTemplate {
                id: nro_domain::MapId(id),
                name: format!("map {id}"),
                planet: 2,
                zones: 26,
                max_players_per_zone: 12,
                map_type: 0,
                bg_type: 5,
                tile_id: 25,
                bg_id: 8,
                mob_spawns: Vec::new(),
                mob_ids: Vec::new(),
                waypoints: Vec::new(),
                npc_spawns: Vec::new(),
                npc_ids: Vec::new(),
                effects: Vec::new(),
            },
        );
    }
    catalog
}

#[test]
fn cooler_capsule_registration_is_idempotent_and_keeps_legacy_items() {
    let mut catalog = fixture();
    let previous_items = catalog.items.clone();
    register(&mut catalog).unwrap();
    let first = catalog.clone();
    register(&mut catalog).unwrap();
    assert_eq!(catalog.items, first.items);
    assert_eq!(catalog.maps, first.maps);
    assert_eq!(catalog.npcs, first.npcs);
    assert_eq!(catalog.shops, first.shops);
    for (id, item) in previous_items {
        assert_eq!(catalog.items[&id], item);
    }
    assert_eq!(
        catalog.items[&CAPSULE_2_TEMPLATE_ID].icon_id,
        CAPSULE_2_ICON_ID
    );
    assert_eq!(
        catalog.items[&CAPSULE_DETECTOR_2_TEMPLATE_ID].icon_id,
        CAPSULE_DETECTOR_2_ICON_ID
    );
    let cooler = &catalog.maps[&COOLER_BUNMA_MAP_ID];
    assert_eq!(cooler.npc_ids, vec![COOLER_BUNMA_NPC_ID]);
    assert_eq!(cooler.npc_spawns[0].position, Position { x: 1560, y: 432 });
    assert!(catalog.maps[&nro_domain::MapId(109)].npc_ids.is_empty());
    let shop = &catalog.shops[&COOLER_BUNMA_SHOP_ID];
    assert_eq!(shop.npc_id, COOLER_BUNMA_NPC_ID);
    assert_eq!(
        shop.tabs[0].offers[0].item_id,
        CAPSULE_DETECTOR_2_TEMPLATE_ID
    );
    assert_eq!(shop.tabs[0].offers[0].cost, CAPSULE_DETECTOR_2_PRICE);
    assert_eq!(shop.tabs[0].offers[0].currency_type, 0);
    catalog.validate().unwrap();
}

#[test]
fn cooler_capsule_registration_rejects_id_collisions() {
    let mut catalog = fixture();
    let mut occupied = catalog.items[&ItemTemplateId(380)].clone();
    occupied.id = CAPSULE_2_TEMPLATE_ID;
    catalog.items.insert(occupied.id, occupied);
    assert!(register(&mut catalog).is_err());
    let mut catalog = fixture();
    let mut occupied = catalog.npcs[&NpcTemplateId(37)].clone();
    occupied.id = COOLER_BUNMA_NPC_ID;
    occupied.name = "Another NPC".to_owned();
    catalog.npcs.insert(occupied.id, occupied);
    assert!(register(&mut catalog).is_err());
}
