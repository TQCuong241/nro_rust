use nro_data::GameCatalog;
use nro_domain::ItemTemplateId;
use std::{fs, path::PathBuf};

fn data_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

#[test]
fn blue_content_renames_vegate_without_changing_the_fusion_costume() {
    let catalog = GameCatalog::from_nosql_dir(&data_root()).unwrap();
    let vegate = &catalog.items[&ItemTemplateId(1763)];
    let gogeta = &catalog.items[&ItemTemplateId(1764)];
    assert_eq!(vegate.name, "Cải trang Vegate Blue");
    assert_eq!(gogeta.name, "Cải trang Gogeta Blue");
    assert_eq!(
        gogeta.description,
        "Ngoại hình hợp thể của Vegate Blue và Goku SSJ Blue."
    );
}

#[test]
fn blue_content_registers_costumes_animation_and_permanent_boss_radar() {
    let catalog = GameCatalog::from_nosql_dir(&data_root()).unwrap();
    for (item_id, icon_id, expected_parts) in [
        (1763, 14381, (2189, 2191, 2192)),
        (1764, 15537, (2193, 2196, 2197)),
    ] {
        let item = &catalog.items[&ItemTemplateId(item_id)];
        assert_eq!(item.item_type, 5);
        assert_eq!(item.gender, 3);
        assert_eq!(item.icon_id, icon_id);
        assert_eq!((item.head, item.body, item.leg), expected_parts);
    }
    let radar = &catalog.items[&ItemTemplateId(1765)];
    assert_eq!(radar.item_type, 27);
    assert_eq!(radar.icon_id, 14777);
    assert!(!radar.is_up_to_up);
    assert!(
        catalog
            .head_frame_sets
            .iter()
            .any(|set| set.frames == [2189, 2190])
    );
    assert!(
        catalog
            .head_frame_sets
            .iter()
            .any(|set| set.frames == [2193, 2194, 2195])
    );
    for (item_id, expected_tab) in [(1763, 18), (1765, 25)] {
        let matches = catalog
            .shops
            .values()
            .flat_map(|shop| {
                shop.tabs.iter().flat_map(move |tab| {
                    tab.offers
                        .iter()
                        .filter(move |offer| offer.item_id == ItemTemplateId(item_id))
                        .map(move |_| (shop.id, tab.id))
                })
            })
            .collect::<Vec<_>>();
        assert_eq!(matches, [(9, expected_tab)]);
    }
}

#[test]
fn blue_content_part_stream_has_complete_frames_and_matching_new_icons() {
    let reference: serde_json::Value = serde_json::from_slice(
        &fs::read(data_root().join("../tools/blue_costume_parts.json")).unwrap(),
    )
    .unwrap();
    let part_rows = fs::read_to_string(data_root().join("mongodb/part.json"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .collect::<Vec<_>>();
    for expected in reference["parts"].as_array().unwrap() {
        let actual = part_rows
            .iter()
            .find(|row| row["_id"] == expected["_id"])
            .unwrap();
        assert_eq!(actual["type"], expected["type"]);
        assert_eq!(actual["data"], expected["data"]);
    }
    let data = fs::read(data_root().join("update_data/part")).unwrap();
    let count = usize::from(u16::from_be_bytes([data[0], data[1]]));
    assert!(count >= 2198);
    let mut offset = 2;
    for part_id in 0..count {
        let expected_part = reference["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|part| part["_id"].as_u64().unwrap() == part_id as u64);
        let part_type = data[offset];
        if let Some(expected) = expected_part {
            assert_eq!(i64::from(part_type), expected["type"].as_i64().unwrap());
        }
        offset += 1;
        let frame_count = match part_type {
            0 => 3,
            1 => 17,
            2 => 14,
            _ => panic!("Invalid type {part_type} for part {part_id}"),
        };
        for frame in 0..frame_count {
            let icon_id = i16::from_be_bytes([data[offset], data[offset + 1]]);
            if let Some(expected) = expected_part {
                let actual_frame = [
                    i64::from(icon_id),
                    i64::from(data[offset + 2] as i8),
                    i64::from(data[offset + 3] as i8),
                ];
                assert_eq!(
                    serde_json::json!(actual_frame),
                    expected["data"][frame],
                    "AWN part {part_id}, frame {frame}"
                );
            }
            if (2189..2198).contains(&part_id) && icon_id != 2955 {
                assert!(matches!(icon_id, 14462..=14494 | 15502..=15536));
                for zoom in 1..=4 {
                    let path = data_root().join(format!("icon/x{zoom}/{icon_id}.png"));
                    assert!(path.is_file(), "Missing {}", path.display());
                }
            }
            if part_id == 2193 && frame == 0 {
                assert_eq!(icon_id, 15502);
            }
            if part_id == 2196 && frame == 0 {
                assert_eq!(icon_id, 15508);
            }
            if part_id == 2197 && frame == 0 {
                assert_eq!(icon_id, 15524);
            }
            offset += 4;
        }
    }
    assert_eq!(offset, data.len());
}

#[test]
fn blue_content_item_icons_are_served_at_each_zoom() {
    for icon_id in [14381, 14462, 14500, 15537, 15538, 14777] {
        for zoom in 1..=4 {
            let message = nro_services::encode_icon_template(&data_root(), zoom, icon_id).unwrap();
            let mut reader = message.reader();
            assert_eq!(reader.read_i32().unwrap(), icon_id);
            let size = reader.read_i32().unwrap();
            assert!(size > 8);
            let image = reader.read_remaining();
            assert_eq!(image.len(), usize::try_from(size).unwrap());
            assert_eq!(&image[..8], b"\x89PNG\r\n\x1a\n");
        }
    }
}

#[test]
fn blue_content_uses_original_awn_portraits_for_all_head_frames() {
    let avatars = fs::read_to_string(data_root().join("mongodb/head_avatar.json"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .collect::<Vec<_>>();
    for (head_id, avatar_id) in [
        (2189, 14500),
        (2190, 14500),
        (2193, 15538),
        (2194, 15538),
        (2195, 15538),
    ] {
        assert!(avatars.iter().any(|row| {
            row["head_id"] == serde_json::json!(head_id)
                && row["avatar_id"] == serde_json::json!(avatar_id)
        }));
    }
}
