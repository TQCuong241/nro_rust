use nro_data::GameCatalog;
use nro_domain::ItemTemplateId;
use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn requested_aura_resources_preserve_images_and_frame_counts_at_all_zooms() {
    let data = root().join("data");
    let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
    for (aura, frames) in [
        (5, 4),
        (10, 4),
        (13, 4),
        (14, 4),
        (16, 4),
        (24, 4),
        (37, 4),
        (77, 24),
        (80, 11),
        (90, 4),
        (95, 4),
    ] {
        for layer in 0..=1 {
            let name = format!("aura_{aura}_{layer}");
            assert_eq!(catalog.image_frame_counts[&name], frames);
            for zoom in 1..=4 {
                let expected =
                    fs::read(data.join(format!("img_by_name/x{zoom}/{name}.png"))).unwrap();
                assert!(expected.starts_with(b"\x89PNG\r\n\x1a\n"));
                let message =
                    nro_services::encode_image_by_name(&data, zoom, &name, frames).unwrap();
                assert_eq!(message.command, 66);
                let mut reader = message.reader();
                assert_eq!(reader.read_utf().unwrap(), name);
                assert_eq!(reader.read_u8().unwrap(), frames);
                assert_eq!(
                    usize::try_from(reader.read_i32().unwrap()).unwrap(),
                    expected.len()
                );
                assert_eq!(reader.read_remaining(), expected);
            }
        }
    }
}

#[test]
fn branded_item_descriptions_use_cuong_bro_with_a_new_catalog_version() {
    let catalog = GameCatalog::from_nosql_dir(&root().join("data")).unwrap();
    for template_id in 1744..=1753 {
        assert_eq!(
            catalog.items[&ItemTemplateId(template_id)].description,
            "C\u{1b0}\u{1edd}ng Bro",
        );
    }
    assert!(
        catalog
            .items
            .values()
            .all(|item| item.description != "NgocRongKrai.Com")
    );
    let versions = nro_services::GameVersions::default();
    assert!(versions.item_version >= 30);
    let properties = fs::read_to_string(root().join("server.properties")).unwrap();
    let configured = properties
        .lines()
        .find_map(|line| line.strip_prefix("server.version.item="))
        .unwrap()
        .parse::<u8>()
        .unwrap();
    assert_eq!(configured, versions.item_version);
}
