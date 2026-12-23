use nro_data::GameCatalog;
use nro_domain::ItemTemplateId;
use serde_json::Value;
use std::{collections::HashMap, fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn manifest() -> Value {
    serde_json::from_slice(&fs::read(root().join("tools/custom_x4_costumes.json")).unwrap())
        .unwrap()
}

fn short(value: &Value) -> i16 {
    i16::try_from(value.as_i64().unwrap()).unwrap()
}

fn fingerprint(content: &[u8]) -> String {
    let hash = content.iter().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016X}")
}

#[test]
fn custom_x4_costumes_register_six_local_uploads_without_external_metadata() {
    let registry = manifest();
    assert_eq!(registry["source"], "local_x4_uploads");
    assert_eq!(registry["external_reference_required"], false);
    assert_eq!(registry["items"].as_array().unwrap().len(), 6);
    let catalog = GameCatalog::from_nosql_dir(&root().join("data")).unwrap();
    for (ordinal, expected) in registry["items"].as_array().unwrap().iter().enumerate() {
        let ident = short(&expected["_id"]);
        assert_eq!(ident, 1793 + i16::try_from(ordinal).unwrap());
        let item = &catalog.items[&ItemTemplateId(ident)];
        assert_eq!((item.item_type, item.gender), (5, 3));
        assert_eq!(item.name, expected["name"].as_str().unwrap());
        assert!(!item.name.contains("AWN") && !item.name.contains("AWM"));
        assert_eq!(item.icon_id, short(&expected["icon_id"]));
        assert_eq!(
            (item.head, item.body, item.leg),
            (
                short(&expected["head"]),
                short(&expected["body"]),
                short(&expected["leg"])
            )
        );
    }
    for expected in registry["head_avatars"].as_array().unwrap() {
        assert_eq!(
            catalog.head_avatars[&i32::from(short(&expected["head_id"]))],
            i32::from(short(&expected["avatar_id"]))
        );
    }
    assert_eq!(registry["head_avatars"].as_array().unwrap().len(), 12);
    for expected in registry["head_frame_sets"].as_array().unwrap() {
        let actual = catalog
            .head_frame_sets
            .iter()
            .find(|set| set.id == short(&expected["_id"]))
            .unwrap();
        assert_eq!(
            actual.frames,
            expected["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(short)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn custom_x4_costumes_append_complete_parts_without_modifying_existing_parts() {
    let registry = manifest();
    let data = fs::read(root().join("data/update_data/part")).unwrap();
    let base_count = registry["base_part_count"].as_u64().unwrap() as usize;
    let base_end = registry["base_part_stream_bytes"].as_u64().unwrap() as usize;
    let additions = registry["parts"].as_array().unwrap();
    assert_eq!(additions.len(), 24);
    assert_eq!(
        fingerprint(&data[2..base_end]),
        registry["base_part_body_fnv1a64"].as_str().unwrap()
    );
    let count = usize::from(u16::from_be_bytes([data[0], data[1]]));
    assert!(count >= base_count + additions.len());
    let mut offset = 2;
    for part_id in 0..count {
        if part_id == base_count {
            assert_eq!(offset, base_end);
        }
        let kind = data[offset];
        let frame_count = match kind {
            0 => 3,
            1 => 17,
            2 => 14,
            _ => panic!("Invalid part type"),
        };
        offset += 1;
        let expected = (base_count..base_count + additions.len())
            .contains(&part_id)
            .then(|| &additions[part_id - base_count]);
        if let Some(expected) = expected {
            assert_eq!(expected["_id"].as_u64().unwrap(), part_id as u64);
            assert_eq!(expected["type"], kind);
            assert_eq!(expected["data"].as_array().unwrap().len(), frame_count);
        }
        for index in 0..frame_count {
            let frame = [
                i64::from(i16::from_be_bytes([data[offset], data[offset + 1]])),
                i64::from(data[offset + 2] as i8),
                i64::from(data[offset + 3] as i8),
            ];
            if let Some(expected) = expected {
                assert_eq!(serde_json::json!(frame), expected["data"][index]);
            }
            offset += 4;
        }
    }
    assert_eq!(offset, data.len());
}

#[test]
fn custom_x4_costumes_serve_all_200_aliases_at_four_zooms() {
    let registry = manifest();
    let icons = registry["icons"].as_array().unwrap();
    assert_eq!(icons.len(), 200);
    assert_eq!(
        icons
            .iter()
            .filter(|icon| icon["existing_alias"] == false)
            .count(),
        126
    );
    let mut identities = std::collections::HashSet::new();
    for icon in icons {
        let uploaded = icon["uploaded_id"].as_u64().unwrap();
        assert!(uploaded > 200_000);
        let ident = i32::from(short(&icon["client_id"]));
        assert!(ident >= 0 && identities.insert(ident));
        for zoom in 1..=4 {
            let packet =
                nro_services::encode_icon_template(&root().join("data"), zoom, ident).unwrap();
            let mut reader = packet.reader();
            assert_eq!(reader.read_i32().unwrap(), ident);
            let length = usize::try_from(reader.read_i32().unwrap()).unwrap();
            let image = reader.read_remaining();
            assert_eq!(length, image.len());
            assert_eq!(
                fingerprint(image),
                icon["zoom_assets"][zoom.to_string()]["fnv1a64"]
                    .as_str()
                    .unwrap()
            );
            let uploaded_path = root().join(format!("data/icon/x{zoom}/{uploaded}.png"));
            if uploaded_path.is_file() {
                assert_eq!(image, fs::read(uploaded_path).unwrap());
            }
        }
    }
}

#[test]
fn custom_x4_costumes_keep_ui_icons_bounded_and_separate_from_world_frames() {
    let registry = manifest();
    for costume in registry["costumes"].as_array().unwrap() {
        for (field, limit) in [("icon_id", 24u32), ("avatar_id", 64u32)] {
            let ident = short(&costume[field]);
            for zoom in 1..=4 {
                let packet = nro_services::encode_icon_template(
                    &root().join("data"),
                    zoom,
                    i32::from(ident),
                )
                .unwrap();
                let mut reader = packet.reader();
                reader.read_i32().unwrap();
                reader.read_i32().unwrap();
                let image = reader.read_remaining();
                let width = u32::from_be_bytes(image[16..20].try_into().unwrap());
                let height = u32::from_be_bytes(image[20..24].try_into().unwrap());
                assert!(
                    width > 0
                        && height > 0
                        && width <= limit * u32::from(zoom)
                        && height <= limit * u32::from(zoom)
                );
            }
        }
    }
    for asset in registry["display_assets"].as_array().unwrap() {
        for zoom in 1..=4 {
            let path = root().join(format!(
                "data/icon/x{zoom}/{}.png",
                short(&asset["client_id"])
            ));
            assert_eq!(
                fingerprint(&fs::read(path).unwrap()),
                asset["zoom_assets"][zoom.to_string()]["fnv1a64"]
                    .as_str()
                    .unwrap()
            );
        }
    }
}

#[test]
fn custom_x4_costumes_do_not_double_draw_torsos_on_composite_leg_frames() {
    let registry = manifest();
    let parts = registry["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| (short(&part["_id"]), part))
        .collect::<HashMap<_, _>>();
    let icons = registry["icons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|icon| {
            (
                icon["uploaded_id"].as_i64().unwrap(),
                short(&icon["client_id"]),
            )
        })
        .collect::<HashMap<_, _>>();
    for costume in registry["costumes"].as_array().unwrap() {
        let body = parts[&short(&costume["body_part"])];
        let leg = parts[&short(&costume["leg_part"])];
        if let Some(composite) = costume["composite_leg_frames"].as_array() {
            for index in composite {
                let index = index.as_u64().unwrap() as usize;
                assert_eq!(body["data"][index], serde_json::json!([2955, 0, 0]));
                assert!(!leg["source_frames"][index].is_null());
            }
        }
        for part in [body, leg] {
            for (source, frame) in part["source_frames"]
                .as_array()
                .unwrap()
                .iter()
                .zip(part["data"].as_array().unwrap())
            {
                assert_eq!(
                    short(&frame[0]),
                    source.as_i64().map_or(2955, |source| icons[&source])
                );
            }
        }
    }
}

#[test]
fn custom_x4_costumes_are_santa_only_with_existing_hidden_option_rules() {
    let registry = manifest();
    let catalog = GameCatalog::from_nosql_dir(&root().join("data")).unwrap();
    for expected in registry["offers"].as_array().unwrap() {
        let ident = ItemTemplateId(short(&expected["temp_id"]));
        let mut count = 0;
        for shop in catalog.shops.values() {
            for tab in &shop.tabs {
                for offer in tab.offers.iter().filter(|offer| offer.item_id == ident) {
                    count += 1;
                    assert_eq!((shop.id, shop.npc_id.0, tab.id), (9, 39, 19));
                    assert_eq!((offer.currency_type, offer.cost), (1, 1));
                    let options = offer.options.iter().map(|option| serde_json::json!({"id": option.option_id, "param": option.param})).collect::<Vec<_>>();
                    assert_eq!(serde_json::json!(options), expected["options"]);
                    assert!(
                        offer
                            .options
                            .iter()
                            .any(|option| option.option_id == 210 && option.param == 10)
                    );
                }
            }
        }
        assert_eq!(count, 1);
    }
    let sql =
        fs::read_to_string(root().join("migrations/20261021_custom_x4_costumes.sql")).unwrap();
    assert_eq!(sql.matches("INSERT INTO `").count(), 4);
    assert_eq!(sql.matches("UPDATE `tab_shop`").count(), 6);
    for forbidden in [
        "DELETE ",
        "DROP ",
        "TRUNCATE ",
        "`player`",
        "`account`",
        "`clan`",
    ] {
        assert!(!sql.contains(forbidden));
    }
}
