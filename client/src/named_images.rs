use crate::{
    assets::{AssetStore, SpriteTexture, decode_png_texture},
    network::NetworkSession,
};
use macroquad::prelude::Texture2D;
use nro_protocol::{MessageReader, ProtocolError};
use crate::web_fs as fs;

pub struct FrameImage {
    pub frames: usize,
    pub declared_frames: u8,
    pub width: u32,
    pub frame_height: u32,
    pub zoom: u8,
    png: Vec<u8>,
    texture: Option<Texture2D>,
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

impl FrameImage {
    pub fn decode(payload: &[u8], zoom: u8) -> Result<(String, Self), ProtocolError> {
        let mut reader = MessageReader::new(payload);
        let name = reader.read_utf()?;
        if !valid_name(&name) {
            return Err(ProtocolError::InvalidFrame("invalid named image"));
        }
        let declared_frames = reader.read_u8()?;
        let length = usize::try_from(reader.read_i32()?)
            .map_err(|_| ProtocolError::InvalidFrame("negative image length"))?;
        let tail = reader.read_remaining();
        if length > 16 * 1024 * 1024 || (tail.len() != length && tail.len() != length + 1) {
            return Err(ProtocolError::InvalidFrame("invalid named image length"));
        }
        let png = tail[..length].to_vec();
        let actual_zoom = if tail.len() == length + 1 {
            let z = tail[length];
            if !(1..=4).contains(&z) {
                return Err(ProtocolError::InvalidFrame("invalid named image zoom"));
            }
            z
        } else {
            zoom
        };
        let (width, height) =
            image::ImageReader::with_format(std::io::Cursor::new(&png), image::ImageFormat::Png)
                .into_dimensions()
                .map_err(|_| ProtocolError::InvalidFrame("invalid named PNG"))?;
        if width == 0
            || width > 16384
            || height > 32768
            || u64::from(width) * u64::from(height) > 16 * 1024 * 1024
        {
            return Err(ProtocolError::InvalidFrame(
                "invalid named image dimensions",
            ));
        }
        image::load_from_memory(&png)
            .map_err(|_| ProtocolError::InvalidFrame("invalid named PNG"))?;
        let frame_height = (height / u32::from(declared_frames.max(1))).max(1);
        Ok((
            name,
            Self {
                frames: (height / frame_height) as usize,
                declared_frames,
                width,
                frame_height,
                zoom: actual_zoom.clamp(1, 4),
                png,
                texture: None,
            },
        ))
    }

    pub fn texture(&mut self) -> Option<SpriteTexture> {
        if self.declared_frames == 0 {
            return None;
        }
        if self.texture.is_none() {
            self.texture = decode_png_texture(&self.png);
            if self.texture.is_some() {
                self.png.clear();
                self.png.shrink_to_fit();
            }
        }
        Some(SpriteTexture {
            texture: self.texture.as_ref()?.clone(),
            zoom: self.zoom,
        })
    }
}

impl AssetStore {
    fn insert_frame_image(&mut self, name: String, image: FrameImage) {
        self.frame_images.insert(name.clone(), image);
        self.missing_frame_images.remove(&name);
        self.requested_frame_images.remove(&name);
    }

    fn frame_image_cache_path(&self, name: &str) -> std::path::PathBuf {
        if self.hd_icons_active() {
            self.cache_dir.join(format!("hd_named_{name}"))
        } else {
            self.cache_dir
                .join(format!("x{}_named_{name}", self.zoom_level))
        }
    }

    pub fn store_frame_image(&mut self, payload: &[u8]) -> Result<String, ProtocolError> {
        let (name, image) = FrameImage::decode(payload, self.zoom_level)?;
        let cache_path = self.frame_image_cache_path(&name);
        self.insert_frame_image(name.clone(), image);
        let _ = fs::write(cache_path, payload);
        Ok(name)
    }

    pub fn frame_image(&mut self, name: &str) -> Option<&mut FrameImage> {
        if !valid_name(name) {
            return None;
        }
        if !self.frame_images.contains_key(name) && !self.missing_frame_images.contains(name) {
            if let Ok(payload) = fs::read(self.frame_image_cache_path(name)) {
                if let Ok((cached_name, image)) = FrameImage::decode(&payload, self.zoom_level) {
                    if cached_name == name {
                        self.insert_frame_image(cached_name, image);
                    }
                }
            }
            if !self.frame_images.contains_key(name) {
                self.missing_frame_images.insert(name.to_owned());
            }
        }
        self.frame_images.get_mut(name)
    }

    pub fn request_frame_image(&mut self, name: &str, net: &mut NetworkSession) {
        if self.frame_image(name).is_some()
            || !valid_name(name)
            || self.requested_frame_images.contains(name)
        {
            return;
        }
        if let Ok(packet) = crate::protocol::build_request_frame_image(name) {
            if net.send(packet) {
                self.requested_frame_images.insert(name.to_owned());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_protocol::MessageWriter;
    use std::{
        path::Path,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn root() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cuongbro-named-image-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn original_named_images_decode_without_a_graphics_context_at_every_zoom() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data");
        for zoom in 1..=4 {
            for name in ["aura_0_0", "aura_0_1"] {
                let packet = nro_services::encode_image_by_name(&data, zoom, name, 4).unwrap();
                let (decoded_name, image) = FrameImage::decode(&packet.payload, zoom).unwrap();
                assert_eq!(decoded_name, name);
                assert_eq!(image.frames, 4);
                assert_eq!(image.zoom, zoom);
                assert!(image.texture.is_none());
            }
        }
    }

    #[test]
    fn all_original_mount_layers_keep_csharp_frame_dimensions_including_empty_layers() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data");
        let catalog = nro_data::GameCatalog::from_nosql_dir(&data).unwrap();
        for template in catalog
            .items
            .values()
            .filter(|template| matches!(template.item_type, 23 | 24) && template.part >= 0)
        {
            for zoom in 1..=4 {
                for layer in 0..=1 {
                    let name = format!("mount_{}_{layer}", template.part);
                    let count = catalog
                        .image_frame_counts
                        .get(&name)
                        .copied()
                        .unwrap_or_default();
                    let packet =
                        nro_services::encode_image_by_name(&data, zoom, &name, count).unwrap();
                    let (_, image) = FrameImage::decode(&packet.payload, zoom)
                        .unwrap_or_else(|error| panic!("{name} x{zoom}: {error:?}"));
                    let (_, height) = image::ImageReader::with_format(
                        std::io::Cursor::new(&image.png),
                        image::ImageFormat::Png,
                    )
                    .into_dimensions()
                    .unwrap();
                    let frame_height = (height / u32::from(count.max(1))).max(1);
                    assert_eq!(image.frame_height, frame_height, "{name} x{zoom}");
                    assert_eq!(image.frames, (height / frame_height) as usize);
                    assert!(image.frame_height * image.frames as u32 <= height);
                    assert!(image.texture.is_none());
                }
            }
        }
    }

    #[test]
    fn named_images_reject_paths_truncation_and_invalid_pngs() {
        for name in ["../secret", "a/b", "", "a\\b", "C:secret"] {
            assert!(!valid_name(name));
        }
        let mut writer = MessageWriter::new();
        writer.write_utf("aura_0_0").unwrap();
        writer.write_u8(4);
        writer.write_i32(4);
        writer.write_bytes(&[1, 2, 3]);
        assert!(FrameImage::decode(&writer.into_message(66).payload, 2).is_err());
    }

    #[test]
    fn requests_deduplicate_retry_after_disconnect_and_load_the_scoped_cache() {
        let root = root();
        let mut assets = AssetStore::standalone(2, &root);
        let (mut net, requests) = NetworkSession::local();
        for _ in 0..3 {
            assets.request_frame_image("aura_0_0", &mut net);
        }
        assert_eq!(requests.try_iter().count(), 1);
        assets.reset_pending_requests();
        assets.request_frame_image("aura_0_0", &mut net);
        assert_eq!(requests.try_iter().count(), 1);
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data");
        let packet = nro_services::encode_image_by_name(&data, 2, "aura_0_0", 4).unwrap();
        assets.store_frame_image(&packet.payload).unwrap();
        assert!(assets.requested_frame_images.is_empty());
        let mut cached = AssetStore::standalone(2, &root);
        assert_eq!(cached.frame_image("aura_0_0").unwrap().frames, 4);
        cached.configure_server("other", 14445);
        assert!(cached.frame_image("aura_0_0").is_none());
        drop(assets);
        drop(cached);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn server_recognizes_the_red_bulma_mount_layer_requests() {
        for name in ["mount_41_0", "mount_41_1"] {
            let request = crate::protocol::build_request_frame_image(name).unwrap();
            assert_eq!(
                nro_services::decode_request(request).unwrap(),
                nro_services::ClientRequest::ImageByName {
                    name: name.to_owned(),
                }
            );
        }
    }

    #[test]
    fn absent_server_frame_metadata_keeps_the_csharp_fallback_path() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data");
        let packet = nro_services::encode_image_by_name(&data, 2, "Skills_24_1_2", 0).unwrap();
        let (_, mut image) = FrameImage::decode(&packet.payload, 2).unwrap();
        assert_eq!(image.declared_frames, 0);
        assert!(image.texture().is_none());
    }

    #[test]
    fn hd_named_images_decode_trailing_zoom_and_upgrade_x2_cache() {
        let root = root();
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data");
        let legacy_packet = nro_services::encode_image_by_name(&data, 2, "aura_0_0", 4).unwrap();
        let hd_packet = nro_services::encode_image_by_name_hd(&data, "aura_0_0", 4).unwrap();

        let (name, decoded) = FrameImage::decode(&hd_packet.payload, 2).unwrap();
        assert_eq!(name, "aura_0_0");
        assert_eq!(decoded.zoom, 4);
        assert_eq!(decoded.frames, 4);
        assert_eq!(decoded.width, 320);

        let mut assets = AssetStore::standalone(2, &root);
        assets.store_frame_image(&legacy_packet.payload).unwrap();
        assets.set_hd_icons(true);
        // Old x2_named_aura_0_0 does not satisfy HD cache, forcing one clean HD upgrade.
        assert!(assets.frame_image("aura_0_0").is_none());

        assets.store_frame_image(&hd_packet.payload).unwrap();
        let mut reloaded = AssetStore::standalone(2, &root);
        reloaded.set_hd_icons(true);
        let cached = reloaded.frame_image("aura_0_0").unwrap();
        assert_eq!(cached.zoom, 4);
        assert_eq!(cached.width, 320);

        drop(assets);
        drop(reloaded);
        fs::remove_dir_all(root).unwrap();
    }
}
