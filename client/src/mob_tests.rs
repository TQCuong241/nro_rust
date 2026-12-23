use super::*;
use nro_protocol::MessageWriter;
use std::{io::Cursor, path::Path};

fn native_mob(id: u8, zoom: u8) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data/mob");
    let mut payload = vec![id];
    payload.extend(std::fs::read(root.join(format!("x{zoom}/{id}"))).unwrap());
    payload
}

fn boss_fixture() -> Vec<u8> {
    let mut frames = MessageWriter::new();
    frames.write_u8(1);
    frames.write_u8(7);
    frames.write_i16(300);
    frames.write_i16(30);
    frames.write_u8(10);
    frames.write_u8(20);
    frames.write_u16(1);
    frames.write_u8(1);
    frames.write_i16(-5);
    frames.write_i16(-20);
    frames.write_u8(7);
    frames.write_u16(1);
    frames.write_i16(0);
    let frames = frames.into_message(0).payload;
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(640, 128)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    let mut packet = MessageWriter::new();
    packet.write_u8(77);
    packet.write_u8(2);
    packet.write_i32(frames.len() as i32);
    packet.write_bytes(&frames);
    packet.write_i32(png.len() as i32);
    packet.write_bytes(&png);
    packet.write_u8(1);
    packet.write_u8(6);
    for _ in 0..6 {
        packet.write_u8(2);
        packet.write_bytes(&[0, 0]);
    }
    packet.into_message(11).payload.to_vec()
}

#[test]
fn classic_mob_decodes_original_composite_frames_and_foot_origin() {
    let sprite = MobSprite::from_packet(&native_mob(0, 2), 2).unwrap();
    assert_eq!(sprite.template_id, 0);
    assert_eq!(sprite.data.frames.len(), 12);
    assert_eq!(
        sprite.data.frames[0],
        [MobFramePiece {
            dx: -12,
            dy: -31,
            image_id: 0
        }]
    );
    assert_eq!((sprite.data.width, sprite.data.height), (26, 33));
    let region = sprite.data.region(0).unwrap();
    assert_eq!(
        sprite.data.frames[0][0].offset(region, false),
        (-12.0, -31.0)
    );
    assert_eq!(
        sprite.data.frames[0][0].offset(region, true),
        (-14.0, -31.0)
    );
    assert!(sprite.texture.is_none());
}

#[test]
fn short_coordinate_boss_uses_image_ids_instead_of_vector_indices() {
    let sprite = MobSprite::from_packet(&boss_fixture(), 2).unwrap();
    assert_eq!(sprite.data.regions[0].id, 7);
    assert_eq!(sprite.data.regions[0].x, 300);
    assert_eq!((sprite.data.width, sprite.data.height), (10, 20));
    assert_eq!(sprite.data.animations.len(), 6);
    assert_eq!(sprite.data.animation_frame(77, 1, 5, 80), 0);
}

#[test]
fn actual_classic_and_boss_packets_decode_at_all_resource_zooms() {
    for zoom in 1..=4 {
        for id in [0, 1, 3, 58, 76, 77, 80, 83, 100] {
            let payload = native_mob(id, zoom);
            let sprite = MobSprite::from_packet(&payload, zoom)
                .unwrap_or_else(|error| panic!("mob {id} x{zoom}: {error}"));
            assert!(!sprite.data.frames.is_empty());
            assert!(sprite.data.width > 0);
            assert!(sprite.data.height > 0);
            assert!(sprite.texture.is_none());
        }
    }
}

#[test]
fn classic_stand_move_and_attack_use_csharp_sequences() {
    let sprite = MobSprite::from_packet(&native_mob(0, 2), 2).unwrap();
    assert_eq!(sprite.data.animation_frame(0, 1, 2, 0), 0);
    assert_eq!(sprite.data.animation_frame(0, 1, 2, 8), 1);
    assert_eq!(sprite.data.animation_frame(0, 1, 5, 4), 3);
    assert_eq!(sprite.data.animation_frame(0, 1, 3, 2), 6);
    assert_eq!(sprite.data.animation_frame(0, 0, 5, 8), 0);
}

#[test]
fn truncated_and_invalid_mob_packets_fail_without_allocating_textures() {
    let payload = boss_fixture();
    let png_end = payload.len() - 20;
    for length in (0..payload.len()).filter(|length| *length != png_end) {
        assert!(
            MobSprite::from_packet(&payload[..length], 2).is_err(),
            "length {length}"
        );
    }
    assert!(MobSprite::from_packet(&[1, 0, 255, 255, 255, 255], 2).is_err());
    let mut invalid_region = payload.clone();
    invalid_region[8..10].copy_from_slice(&640_i16.to_be_bytes());
    assert!(MobSprite::from_packet(&invalid_region, 2).is_err());
}
