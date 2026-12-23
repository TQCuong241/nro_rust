use crate::ServiceError;
use nro_domain::{MapId, Position};
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

const TILE_SIZE: i16 = 24;
const TILE_TOP: i32 = 2;
type GeometryCache = Arc<RwLock<HashMap<(MapId, i8), Arc<MapGeometry>>>>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MapGeometry {
    width: usize,
    height: usize,
    tiles: Vec<u8>,
    top_tiles: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct MapGeometryCache {
    data_directory: PathBuf,
    geometries: GeometryCache,
    widths: Arc<RwLock<HashMap<MapId, i32>>>,
}

impl MapGeometryCache {
    #[must_use]
    pub fn new(data_directory: PathBuf) -> Self {
        Self {
            data_directory,
            geometries: Arc::new(RwLock::new(HashMap::new())),
            widths: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    #[must_use]
    pub fn map_width_pixels(&self, map_id: MapId) -> Option<i32> {
        if let Some(width) = self
            .widths
            .read()
            .expect("map width cache poisoned")
            .get(&map_id)
        {
            return Some(*width);
        }
        let mut file = std::fs::File::open(
            self.data_directory
                .join("map")
                .join("tile_map_data")
                .join(map_id.0.to_string()),
        )
        .ok()?;
        let mut header = [0];
        file.read_exact(&mut header).ok()?;
        let width = i32::from(header[0]) * i32::from(TILE_SIZE);
        let mut widths = self.widths.write().expect("map width cache poisoned");
        Some(*widths.entry(map_id).or_insert(width))
    }

    pub fn load(&self, map_id: MapId, tile_id: i8) -> Result<Arc<MapGeometry>, ServiceError> {
        let key = (map_id, tile_id);
        if let Some(geometry) = self
            .geometries
            .read()
            .expect("map geometry cache poisoned")
            .get(&key)
            .cloned()
        {
            return Ok(geometry);
        }
        let geometry = Arc::new(MapGeometry::load(&self.data_directory, map_id, tile_id)?);
        let mut geometries = self
            .geometries
            .write()
            .expect("map geometry cache poisoned");
        Ok(geometries.entry(key).or_insert(geometry).clone())
    }
}

impl MapGeometry {
    pub fn load(data_directory: &Path, map_id: MapId, tile_id: i8) -> Result<Self, ServiceError> {
        let tile_map = std::fs::read(
            data_directory
                .join("map")
                .join("tile_map_data")
                .join(map_id.0.to_string()),
        )?;
        let (width, height, tiles) = parse_tile_map(&tile_map)?;
        let tile_sets = std::fs::read(data_directory.join("map").join("tile_set_info"))?;
        let top_tiles = parse_top_tiles(&tile_sets, tile_id)?;
        Ok(Self {
            width,
            height,
            tiles,
            top_tiles,
        })
    }

    #[must_use]
    pub fn width_pixels(&self) -> i16 {
        i16::try_from(self.width.saturating_mul(usize::from(TILE_SIZE as u16))).unwrap_or(i16::MAX)
    }

    #[must_use]
    pub fn height_pixels(&self) -> i16 {
        i16::try_from(self.height.saturating_mul(usize::from(TILE_SIZE as u16))).unwrap_or(i16::MAX)
    }

    #[must_use]
    pub fn y_physic_in_top(&self, x: i16, y: i16) -> i16 {
        if x < 0 || y < 0 {
            return y;
        }
        let column = usize::try_from(x / TILE_SIZE).unwrap_or(usize::MAX);
        let start_row = usize::try_from(y / TILE_SIZE).unwrap_or(usize::MAX);
        if column >= self.width || start_row >= self.height {
            return y;
        }
        if self.is_top(start_row, column) {
            return y;
        }
        (start_row..self.height)
            .find(|row| self.is_top(*row, column))
            .and_then(|row| i16::try_from(row.saturating_mul(usize::from(TILE_SIZE as u16))).ok())
            .unwrap_or_default()
    }

    pub fn random_ground_position(
        &self,
        minimum_x: i16,
        maximum_x: i16,
        start_y: i16,
        seed: u64,
    ) -> Result<Position, ServiceError> {
        if minimum_x > maximum_x {
            return Err(ServiceError::InvalidState("invalid map drop range"));
        }
        let span = i32::from(maximum_x)
            .checked_sub(i32::from(minimum_x))
            .and_then(|value| value.checked_add(1))
            .and_then(|value| u64::try_from(value).ok())
            .ok_or(ServiceError::InvalidState("invalid map drop range"))?;
        let mixed = splitmix64(seed);
        let offset = i16::try_from(mixed % span)
            .map_err(|_| ServiceError::InvalidState("map drop range is too wide"))?;
        let x = minimum_x
            .checked_add(offset)
            .ok_or(ServiceError::InvalidState("map drop position overflow"))?;
        Ok(Position {
            x,
            y: self.y_physic_in_top(x, start_y),
        })
    }

    fn is_top(&self, row: usize, column: usize) -> bool {
        self.tiles
            .get(row.saturating_mul(self.width).saturating_add(column))
            .is_some_and(|tile| self.top_tiles.contains(tile))
    }
}

fn parse_tile_map(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), ServiceError> {
    let [width, height, ..] = bytes else {
        return Err(ServiceError::InvalidState("tile map header is truncated"));
    };
    let width = usize::from(*width);
    let height = usize::from(*height);
    if width == 0 || height == 0 {
        return Err(ServiceError::InvalidState("tile map dimensions are empty"));
    }
    let tile_count = width
        .checked_mul(height)
        .ok_or(ServiceError::InvalidState("tile map dimensions overflow"))?;
    let end = 2_usize
        .checked_add(tile_count)
        .ok_or(ServiceError::InvalidState("tile map length overflow"))?;
    let tiles = bytes
        .get(2..end)
        .ok_or(ServiceError::InvalidState("tile map payload is truncated"))?
        .to_vec();
    Ok((width, height, tiles))
}

fn parse_top_tiles(bytes: &[u8], tile_id: i8) -> Result<Vec<u8>, ServiceError> {
    let tile_set_index = usize::try_from(tile_id)
        .ok()
        .and_then(|value| value.checked_sub(1))
        .ok_or(ServiceError::InvalidState("map tile id must be positive"))?;
    let (&tile_set_count, mut remainder) = bytes
        .split_first()
        .ok_or(ServiceError::InvalidState("tile set data is empty"))?;
    if tile_set_index >= usize::from(tile_set_count) {
        return Err(ServiceError::InvalidState("map tile id is unavailable"));
    }
    for current_set in 0..usize::from(tile_set_count) {
        let (&group_count, next) = remainder.split_first().ok_or(ServiceError::InvalidState(
            "tile set group count is truncated",
        ))?;
        remainder = next;
        let mut top_tiles = None;
        for _ in 0..group_count {
            let type_bytes: [u8; 4] = remainder
                .get(..4)
                .ok_or(ServiceError::InvalidState("tile type is truncated"))?
                .try_into()
                .map_err(|_| ServiceError::InvalidState("tile type is truncated"))?;
            remainder = &remainder[4..];
            let (&index_count, next) = remainder
                .split_first()
                .ok_or(ServiceError::InvalidState("tile index count is truncated"))?;
            remainder = next;
            let (indices, next) = remainder
                .split_at_checked(usize::from(index_count))
                .ok_or(ServiceError::InvalidState("tile indices are truncated"))?;
            remainder = next;
            if current_set == tile_set_index && i32::from_be_bytes(type_bytes) == TILE_TOP {
                top_tiles = Some(indices.to_vec());
            }
        }
        if current_set == tile_set_index {
            return top_tiles.ok_or(ServiceError::InvalidState(
                "tile set has no top-surface indices",
            ));
        }
    }
    Err(ServiceError::InvalidState("map tile id is unavailable"))
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn map_width_cache_is_directory_scoped_shared_by_clones_and_retries_missing_assets() {
        let root = std::env::temp_dir().join(format!(
            "nro-map-width-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first = root.join("first");
        let second = root.join("second");
        for directory in [&first, &second] {
            std::fs::create_dir_all(directory.join("map/tile_map_data")).unwrap();
        }
        let cache = MapGeometryCache::new(first.clone());
        assert_eq!(cache.map_width_pixels(MapId(0)), None);
        std::fs::write(first.join("map/tile_map_data/0"), [12]).unwrap();
        std::fs::write(second.join("map/tile_map_data/0"), [20]).unwrap();
        assert_eq!(cache.map_width_pixels(MapId(0)), Some(288));
        assert_eq!(
            MapGeometryCache::new(second).map_width_pixels(MapId(0)),
            Some(480)
        );
        std::fs::remove_file(first.join("map/tile_map_data/0")).unwrap();
        assert_eq!(cache.clone().map_width_pixels(MapId(0)), Some(288));
        assert_eq!(
            MapGeometryCache::new(first).map_width_pixels(MapId(0)),
            None
        );
        assert!(
            root.canonicalize()
                .unwrap()
                .starts_with(std::env::temp_dir().canonicalize().unwrap())
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "requires external binary asset pack"]
    fn map_52_geometry_matches_the_java_binary_resources() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let geometry = MapGeometry::load(&data, MapId(52), 9).unwrap();

        assert_eq!(geometry.width_pixels(), 768);
        assert_eq!(geometry.height_pixels(), 480);
        assert_eq!(geometry.y_physic_in_top(100, 100), 336);
        assert_eq!(geometry.y_physic_in_top(668, 100), 336);

        let position = geometry
            .random_ground_position(100, geometry.width_pixels() - 100, 100, 7)
            .unwrap();
        assert!((100..=668).contains(&position.x));
        assert_eq!(position.y, 336);
    }

    #[test]
    fn malformed_tile_resources_are_rejected() {
        assert!(parse_tile_map(&[1]).is_err());
        assert!(parse_tile_map(&[2, 2, 1]).is_err());
        assert!(parse_top_tiles(&[], 1).is_err());
        assert!(parse_top_tiles(&[1, 0], 0).is_err());
    }
}
