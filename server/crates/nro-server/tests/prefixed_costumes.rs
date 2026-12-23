use nro_data::GameCatalog;
use nro_domain::ItemTemplateId;
use serde_json::Value;
use std::{collections::HashMap, fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn manifest() -> Value {
    serde_json::from_slice(&fs::read(root().join("tools/prefixed_costumes.json")).unwrap()).unwrap()
}

fn short(value: &Value) -> i16 {
    i16::try_from(value.as_i64().unwrap()).unwrap()
}

#[test]
fn prefixed_costumes_use_bounded_item_icons_and_portraits() {
    let registry = manifest();
    for costume in registry["costumes"].as_array().unwrap() {
        for (field, logical_limit) in [("icon_id", 24), ("avatar_id", 64)] {
            let icon_id = short(&costume[field]);
            for zoom in 1..=4 {
                let message = nro_services::encode_icon_template(
                    &root().join("data"),
                    zoom,
                    i32::from(icon_id),
                )
                .unwrap();
                let mut reader = message.reader();
                assert_eq!(reader.read_i32().unwrap(), i32::from(icon_id));
                let length = usize::try_from(reader.read_i32().unwrap()).unwrap();
                let image = reader.read_remaining();
                assert_eq!(image.len(), length);
                let width = u32::from_be_bytes(image[16..20].try_into().unwrap());
                let height = u32::from_be_bytes(image[20..24].try_into().unwrap());
                let limit = logical_limit * u32::from(zoom);
                assert!(
                    width > 0 && height > 0 && width <= limit && height <= limit,
                    "Item {} {field} {icon_id}: {width}x{height} exceeds {limit} at zoom {zoom}",
                    costume["item_id"]
                );
            }
        }
    }
}

#[test]
fn prefixed_costumes_god_and_blue_ui_match_their_world_heads() {
    let registry = manifest();
    let catalog = GameCatalog::from_nosql_dir(&root().join("data")).unwrap();
    let assets = registry["display_assets"].as_array().unwrap();
    for (item_id, source_icon, source_head) in [(1787, 17438, 2016), (1788, 17437, 2019)] {
        let costume = registry["costumes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|costume| costume["item_id"] == item_id)
            .unwrap();
        assert_eq!(costume["source_heads"][0], source_head);
        let item = &catalog.items[&ItemTemplateId(item_id)];
        for (role, actual_id) in [
            ("item", i32::from(item.icon_id)),
            ("avatar", catalog.head_avatars[&i32::from(item.head)]),
        ] {
            let asset = assets
                .iter()
                .find(|asset| asset["item_id"] == item_id && asset["role"] == role)
                .unwrap();
            assert_eq!(asset["source_client_id"], source_icon);
            assert_eq!(asset["client_id"], actual_id);
            assert_ne!(actual_id, source_icon);
        }
    }
}

#[test]
fn prefixed_costumes_do_not_display_import_branding() {
    let registry = manifest();
    let catalog = GameCatalog::from_nosql_dir(&root().join("data")).unwrap();
    for costume in registry["costumes"].as_array().unwrap() {
        let item = &catalog.items[&ItemTemplateId(short(&costume["item_id"]))];
        for text in [&item.name, &item.description] {
            let text = text.to_uppercase();
            assert!(!text.contains("AWN") && !text.contains("AWM"), "{text}");
        }
    }
}

#[test]
fn prefixed_costumes_register_complete_catalog_metadata() {
    let registry = manifest();
    let catalog = GameCatalog::from_nosql_dir(&root().join("data")).unwrap();
    assert_eq!(registry["costumes"].as_array().unwrap().len(), 24);
    for (ordinal, expected) in registry["items"].as_array().unwrap().iter().enumerate() {
        let item_id = short(&expected["_id"]);
        assert_eq!(item_id, 1766 + i16::try_from(ordinal).unwrap());
        let item = &catalog.items[&ItemTemplateId(item_id)];
        assert_eq!(item.name, expected["name"].as_str().unwrap());
        assert_eq!((item.item_type, item.gender), (5, 3));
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
    for expected in registry["parts"].as_array().unwrap() {
        let part_id = i32::from(short(&expected["_id"]));
        let part = &catalog.parts[&part_id];
        assert_eq!(
            i64::from(part.part_type),
            expected["type"].as_i64().unwrap()
        );
        assert_eq!(
            serde_json::from_str::<Value>(&part.data).unwrap(),
            expected["data"]
        );
    }
    for expected in registry["head_avatars"].as_array().unwrap() {
        assert_eq!(
            catalog.head_avatars[&i32::from(short(&expected["head_id"]))],
            i32::from(short(&expected["avatar_id"]))
        );
    }
    for expected in registry["head_frame_sets"].as_array().unwrap() {
        let frames = expected["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(short)
            .collect::<Vec<_>>();
        assert!(
            catalog
                .head_frame_sets
                .iter()
                .any(|set| { set.id == short(&expected["_id"]) && set.frames == frames })
        );
    }
}

#[test]
fn prefixed_costumes_keep_original_parts_and_exact_awn_offsets() {
    let registry = manifest();
    let data = fs::read(root().join("data/update_data/part")).unwrap();
    let base_count = registry["base_part_count"].as_u64().unwrap() as usize;
    let base_end = registry["base_part_stream_bytes"].as_u64().unwrap() as usize;
    let parts = registry["parts"].as_array().unwrap();
    let count = usize::from(u16::from_be_bytes([data[0], data[1]]));
    assert!(count >= base_count + parts.len());
    let fingerprint = data[2..base_end]
        .iter()
        .fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        });
    assert_eq!(
        format!("{fingerprint:016X}"),
        registry["base_part_body_fnv1a64"].as_str().unwrap()
    );
    let icons = registry["icons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|icon| {
            (
                icon["source_id"].as_i64().unwrap(),
                icon["client_id"].as_i64().unwrap(),
            )
        })
        .collect::<HashMap<_, _>>();
    let mut offset = 2;
    for part_id in 0..count {
        if part_id == base_count {
            assert_eq!(offset, base_end);
        }
        let part_type = data[offset];
        offset += 1;
        let frame_count = match part_type {
            0 => 3,
            1 => 17,
            2 => 14,
            _ => panic!("Invalid part type {part_type} at {part_id}"),
        };
        let expected = (base_count..base_count + parts.len())
            .contains(&part_id)
            .then(|| &parts[part_id - base_count]);
        if let Some(expected) = expected {
            assert_eq!(part_id as u64, expected["_id"].as_u64().unwrap());
            assert_eq!(i64::from(part_type), expected["type"].as_i64().unwrap());
            assert_eq!(frame_count, expected["data"].as_array().unwrap().len());
        }
        for frame_index in 0..frame_count {
            let actual = [
                i64::from(i16::from_be_bytes([data[offset], data[offset + 1]])),
                i64::from(data[offset + 2] as i8),
                i64::from(data[offset + 3] as i8),
            ];
            if let Some(expected) = expected {
                let source = expected["source_data"][frame_index].as_array().unwrap();
                let source_icon = source[0].as_i64().unwrap();
                let expected_frame = [
                    icons.get(&source_icon).copied().unwrap_or(source_icon),
                    source[1].as_i64().unwrap(),
                    source[2].as_i64().unwrap(),
                ];
                assert_eq!(
                    actual, expected_frame,
                    "Part {part_id}, frame {frame_index}"
                );
                assert_eq!(serde_json::json!(actual), expected["data"][frame_index]);
                assert!((0..=i64::from(i16::MAX)).contains(&actual[0]));
            }
            offset += 4;
        }
    }
    assert_eq!(offset, data.len());
}

#[test]
fn prefixed_costumes_serve_all_four_alias_zooms() {
    let registry = manifest();
    let icons = registry["icons"].as_array().unwrap();
    assert_eq!(icons.len(), 757);
    let mut client_ids = std::collections::HashSet::new();
    let mut clarified_group = Vec::new();
    for icon in icons {
        let uploaded = icon["uploaded_id"].as_u64().unwrap();
        let source_id = icon["source_id"].as_u64().unwrap();
        let client_id = i32::from(short(&icon["client_id"]));
        assert!(client_id >= 0 && client_ids.insert(client_id));
        assert_eq!(uploaded.to_string(), format!("2{source_id}"));
        if (21839..=21875).contains(&source_id) {
            clarified_group.push(uploaded);
        }
        for zoom in 1..=4 {
            let expected = &icon["zoom_assets"][zoom.to_string()];
            let message =
                nro_services::encode_icon_template(&root().join("data"), zoom, client_id).unwrap();
            let mut reader = message.reader();
            assert_eq!(reader.read_i32().unwrap(), client_id);
            let size = usize::try_from(reader.read_i32().unwrap()).unwrap();
            let image = reader.read_remaining();
            assert_eq!(image.len(), size);
            assert!(size >= 24);
            assert_eq!(&image[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(
                u64::from(u32::from_be_bytes(image[16..20].try_into().unwrap())),
                expected["width"].as_u64().unwrap()
            );
            assert_eq!(
                u64::from(u32::from_be_bytes(image[20..24].try_into().unwrap())),
                expected["height"].as_u64().unwrap()
            );
            let uploaded_path = root().join(format!("data/icon/x{zoom}/{uploaded}.png"));
            if uploaded_path.is_file() {
                assert_eq!(
                    image,
                    fs::read(uploaded_path).unwrap(),
                    "Uploaded icon {uploaded}, zoom {zoom}"
                );
            }
        }
    }
    clarified_group.sort_unstable();
    assert_eq!(clarified_group, (221839..=221875).collect::<Vec<_>>());
}

#[test]
fn x4_icon_uploads_have_complete_lower_zoom_files() {
    let icon_directory = root().join("data/icon");
    let mut icons = 0;
    for entry in fs::read_dir(icon_directory.join("x4")).unwrap() {
        let entry = entry.unwrap();
        if !entry
            .path()
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            continue;
        }
        icons += 1;
        let stem = entry
            .path()
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap()
            .to_string();
        if stem
            .parse::<i64>()
            .map_or(false, |ident| ident > i64::from(i16::MAX))
        {
            continue;
        }
        for zoom in 1..=3 {
            let destination = icon_directory
                .join(format!("x{zoom}"))
                .join(entry.file_name());
            assert!(
                destination.is_file(),
                "Missing zoom artwork: {}",
                destination.display()
            );
        }
    }
    assert!(icons > 0);
}

#[test]
fn prefixed_costumes_are_santa_only_with_explicit_prices_and_options() {
    let registry = manifest();
    let catalog = GameCatalog::from_nosql_dir(&root().join("data")).unwrap();
    for expected in registry["offers"].as_array().unwrap() {
        let item_id = ItemTemplateId(short(&expected["temp_id"]));
        let mut matches = 0;
        for shop in catalog.shops.values() {
            for tab in &shop.tabs {
                for offer in tab.offers.iter().filter(|offer| offer.item_id == item_id) {
                    matches += 1;
                    assert_eq!((shop.id, shop.npc_id.0, tab.id), (9, 39, 19));
                    assert_eq!((offer.currency_type, offer.cost), (1, 1));
                    let options = offer.options.iter().map(|option| {
                        serde_json::json!({"id": option.option_id, "param": option.param})
                    }).collect::<Vec<_>>();
                    assert_eq!(serde_json::json!(options), expected["options"]);
                }
            }
        }
        assert_eq!(matches, 1, "Missing or duplicate offer for {}", item_id.0);
    }
}

#[test]
fn prefixed_costumes_sql_only_exports_catalog_and_santa_offers() {
    let sql =
        fs::read_to_string(root().join("migrations/20261021_prefixed_awn_costumes.sql")).unwrap();
    assert!(sql.starts_with("SET NAMES utf8mb4;\n\nSTART TRANSACTION;"));
    assert!(sql.ends_with("COMMIT;\n"));
    assert_eq!(sql.matches("INSERT INTO `").count(), 4);
    assert_eq!(sql.matches("UPDATE `tab_shop`").count(), 24);
    for table in [
        "item_template",
        "part",
        "head_avatar",
        "array_head_2_frames",
    ] {
        assert_eq!(sql.matches(&format!("INSERT INTO `{table}` ")).count(), 1);
    }
    for forbidden in [
        "DELETE ",
        "TRUNCATE ",
        "DROP ",
        "`account`",
        "`player`",
        "`clan`",
    ] {
        assert!(!sql.contains(forbidden), "Unexpected SQL: {forbidden}");
    }
    for pending in manifest()["pending"].as_array().unwrap() {
        assert!(
            pending["reason"]
                .as_str()
                .unwrap()
                .contains("No matching part")
        );
    }
}
