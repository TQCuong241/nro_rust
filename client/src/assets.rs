use crate::{
    clock::Instant,
    ui_text::Font,
    web_fs as fs,
};
use macroquad::prelude::{Color, FilterMode, Image, Rect, Texture2D, load_ttf_font_from_bytes};
use nro_protocol::{MessageReader, ProtocolError};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    hash::Hash,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::Duration,
};

const MAX_CACHED_ICONS: usize = 1_536;
const TARGET_CACHED_ICONS: usize = 1_152;
const MAX_CACHED_ICONS_LOW: usize = 640;
const TARGET_CACHED_ICONS_LOW: usize = 480;
const MAX_CACHED_BG_ITEMS: usize = 320;
const TARGET_CACHED_BG_ITEMS: usize = 240;
const MAX_CACHED_BG_ITEMS_LOW: usize = 220;
const TARGET_CACHED_BG_ITEMS_LOW: usize = 150;
const MAX_CACHED_TILES: usize = 256;
const TARGET_CACHED_TILES: usize = 180;
const MAX_CACHED_MOBS: usize = 72;
const TARGET_CACHED_MOBS: usize = 48;
const MAX_CACHED_MOBS_LOW: usize = 48;
const TARGET_CACHED_MOBS_LOW: usize = 32;
const MAX_CACHED_GAME_TEXTURES: usize = 160;
const TARGET_CACHED_GAME_TEXTURES: usize = 110;
pub const UI_RESOURCE_ZOOM: u8 = 4;

fn uses_ui_resource_zoom(name: &str) -> bool {
    // Inventory icons and character parts also share this sprite atlas.
    if name.starts_with("img/Big") {
        return true;
    }
    let Some((folder, _)) = name.split_once('/') else {
        return false;
    };
    ["mainImage", "IconChucNang", "Bag", "pc", "logo", "radar"]
        .iter()
        .any(|ui_folder| folder.eq_ignore_ascii_case(ui_folder))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum DecodeKey {
    Icon(i32),
    BgItem(i16),
    Tile((u8, usize)),
}

#[derive(Clone, Debug)]
enum DecodeCandidate {
    File(PathBuf, u8),
    VersionedCache {
        image_path: PathBuf,
        version_path: PathBuf,
        expected_version: Option<u8>,
        zoom: u8,
    },
    HdMetaCache {
        cache_dir: PathBuf,
        icon_id: i32,
        expected_version: Option<u8>,
    },
}

fn read_decode_candidate(candidate: DecodeCandidate) -> Option<(Vec<u8>, u8)> {
    match candidate {
        DecodeCandidate::File(path, zoom) => fs::read(path).ok().map(|bytes| (bytes, zoom)),
        DecodeCandidate::VersionedCache {
            image_path,
            version_path,
            expected_version,
            zoom,
        } => {
            if let Some(expected) = expected_version {
                let actual = fs::read(version_path).ok()?;
                if actual != [expected] {
                    return None;
                }
            }
            fs::read(image_path).ok().map(|bytes| (bytes, zoom))
        }
        DecodeCandidate::HdMetaCache {
            cache_dir,
            icon_id,
            expected_version,
        } => {
            let meta = fs::read(cache_dir.join(format!("hd_icon_{icon_id}.meta"))).ok()?;
            if meta.len() != 3 {
                return None;
            }
            let zoom = meta[0];
            if !(1..=4).contains(&zoom) {
                return None;
            }
            if let Some(expected) = expected_version {
                if meta[1] != 1 || meta[2] != expected {
                    return None;
                }
            }
            fs::read(cache_dir.join(format!("x{zoom}_icon_{icon_id}.png")))
                .ok()
                .map(|bytes| (bytes, zoom))
        }
    }
}

struct DecodeJob {
    key: DecodeKey,
    revision: u64,
    candidates: Vec<DecodeCandidate>,
}

struct DecodedImage {
    key: DecodeKey,
    revision: u64,
    zoom: u8,
    rgba: Option<image::RgbaImage>,
}

struct AsyncPngDecoder {
    job_tx: SyncSender<DecodeJob>,
    result_rx: Receiver<DecodedImage>,
}

impl AsyncPngDecoder {
    fn spawn() -> Self {
        let (job_tx, job_rx) = mpsc::sync_channel::<DecodeJob>(1_024);
        let (result_tx, result_rx) = mpsc::sync_channel::<DecodedImage>(1_024);
        let _ = thread::Builder::new()
            .name("nro-png-decoder".to_owned())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let mut decoded_out = None;
                    let mut chosen_zoom = 1_u8;
                    for candidate in job.candidates {
                        if let Some((bytes, zoom)) = read_decode_candidate(candidate) {
                            if let Ok(img) = image::load_from_memory(&bytes) {
                                let rgba = img.to_rgba8();
                                if rgba.width() > 0 && rgba.height() > 0 {
                                    decoded_out = Some(rgba);
                                    chosen_zoom = zoom;
                                    break;
                                }
                            }
                        }
                    }
                    if result_tx
                        .send(DecodedImage {
                            key: job.key,
                            revision: job.revision,
                            zoom: chosen_zoom,
                            rgba: decoded_out,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
        Self { job_tx, result_rx }
    }
}

fn evict_lru_map<K, V, F>(
    map: &mut HashMap<K, V>,
    lru: &mut HashMap<K, u64>,
    max_cap: usize,
    target_cap: usize,
    mut is_pinned: F,
) -> usize
where
    K: Clone + Eq + Hash,
    F: FnMut(&K) -> bool,
{
    if map.len() <= max_cap {
        return 0;
    }
    let to_remove = map.len().saturating_sub(target_cap);
    let mut candidates: Vec<(u64, K)> = map
        .keys()
        .filter(|k| !is_pinned(k))
        .map(|k| (lru.get(k).copied().unwrap_or(0), k.clone()))
        .collect();
    if candidates.is_empty() {
        return 0;
    }
    candidates.sort_unstable_by_key(|(ts, _)| *ts);
    let mut evicted = 0;
    for (_, key) in candidates.into_iter().take(to_remove) {
        if map.remove(&key).is_some() {
            lru.remove(&key);
            evicted += 1;
        }
    }
    evicted
}

const FALLBACK_UI_FONT: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");

fn game_ui_font_bytes() -> &'static [u8] {
    crate::bootstrap_assets::get("font/barmeneb.ttf").unwrap_or(FALLBACK_UI_FONT)
}

fn load_ttf_linear(bytes: &[u8]) -> Option<Font> {
    let mut font = load_ttf_font_from_bytes(bytes).ok()?;
    font.set_filter(FilterMode::Linear);
    Some(Font::new(font))
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PartImage {
    pub id: i16,
    pub dx: i8,
    pub dy: i8,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Part {
    pub part_type: u8,
    pub images: Vec<PartImage>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SmallAtlasRegion {
    pub atlas_index: u8,
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
}

impl SmallAtlasRegion {
    pub fn fits_atlas(&self, width: f32, height: f32, zoom: u8) -> bool {
        let zoom = f32::from(zoom.max(1));
        (0..256).contains(&self.x)
            && (0..256).contains(&self.y)
            && (1..256).contains(&self.w)
            && (1..256).contains(&self.h)
            && f32::from(self.x + self.w) * zoom <= width
            && f32::from(self.y + self.h) * zoom <= height
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EffectInfoPaint {
    pub dx: i8,
    pub dy: i8,
    pub id_img: i16,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EffectCharPaint {
    pub id_ef: i16,
    pub arr_ef_info: Vec<EffectInfoPaint>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ArrowPaint {
    pub id: i16,
    pub img_id: [i16; 3],
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DartInfo {
    pub id: i16,
    pub n_update: i16,
    pub va: i32,
    pub xd_percent: i16,
    pub tail: Vec<i16>,
    pub tail_border: Vec<i16>,
    pub xd1: Vec<i16>,
    pub xd2: Vec<i16>,
    pub head: Vec<Vec<i16>>,
    pub head_border: Vec<Vec<i16>>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SkillInfoPaint {
    pub status: i8,
    pub eff_s0_id: i16,
    pub e0dx: i16,
    pub e0dy: i16,
    pub eff_s1_id: i16,
    pub e1dx: i16,
    pub e1dy: i16,
    pub eff_s2_id: i16,
    pub e2dx: i16,
    pub e2dy: i16,
    pub arrow_id: i16,
    pub adx: i16,
    pub ady: i16,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SkillPaint {
    pub id: i16,
    pub effect_happen_on_mob: i16,
    pub num_eff: u8,
    pub skill_stand: Vec<SkillInfoPaint>,
    pub skill_fly: Vec<SkillInfoPaint>,
}

#[derive(Clone)]
pub struct SmallImageSprite {
    pub texture: Texture2D,
    pub source: Rect,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone)]
pub struct GameTexture {
    pub texture: Texture2D,
    pub zoom: u8,
    pub top_color: Color,
    pub bottom_color: Color,
}

impl GameTexture {
    pub fn width(&self) -> f32 {
        self.texture.width() / f32::from(self.zoom)
    }
    pub fn height(&self) -> f32 {
        self.texture.height() / f32::from(self.zoom)
    }
}

pub const CHAR_INFO: [[[i16; 3]; 4]; 33] = [
    [[0, -13, 34], [1, -8, 10], [1, -9, 16], [1, -9, 45]],
    [[0, -13, 35], [1, -8, 10], [1, -9, 17], [1, -9, 46]],
    [[1, -10, 33], [2, -10, 11], [2, -8, 16], [1, -12, 49]],
    [[1, -10, 32], [3, -12, 10], [3, -11, 15], [1, -13, 47]],
    [[1, -10, 34], [4, -8, 11], [4, -7, 17], [1, -12, 47]],
    [[1, -10, 34], [5, -12, 11], [5, -9, 17], [1, -13, 49]],
    [[1, -10, 33], [6, -10, 10], [6, -8, 16], [1, -12, 47]],
    [[0, -9, 36], [7, -5, 17], [7, -11, 25], [1, -8, 49]],
    [[0, -7, 35], [0, -18, 22], [7, -10, 25], [1, -7, 48]],
    [[1, -11, 35], [10, -3, 25], [12, -10, 26], [0, 0, 0]],
    [[1, -11, 37], [11, -3, 25], [12, -11, 27], [0, 0, 0]],
    [[0, -14, 34], [12, -8, 21], [9, -7, 31], [0, 0, 0]],
    [[0, -12, 35], [8, -5, 14], [8, -15, 29], [1, -9, 49]],
    [[1, -9, 34], [9, -12, 9], [10, -7, 19], [0, 0, 0]],
    [[1, -13, 34], [9, -12, 9], [11, -10, 19], [0, 0, 0]],
    [[1, -8, 32], [9, -12, 9], [2, -6, 15], [0, 0, 0]],
    [[1, -8, 32], [9, -12, 9], [13, -12, 16], [0, 0, 0]],
    [[0, -10, 31], [9, -12, 9], [7, -13, 20], [0, 0, 0]],
    [[0, -11, 32], [9, -12, 9], [8, -15, 26], [0, 0, 0]],
    [[0, -9, 33], [9, -12, 9], [14, -8, 18], [0, 0, 0]],
    [[0, -11, 33], [9, -12, 9], [15, -6, 19], [0, 0, 0]],
    [[0, -16, 31], [9, -12, 9], [9, -8, 28], [0, 0, 0]],
    [[0, -14, 34], [1, -8, 10], [8, -16, 28], [0, 0, 0]],
    [[0, -8, 36], [7, -5, 17], [0, -5, 25], [0, 0, 0]],
    [[0, -9, 31], [9, -12, 9], [0, -6, 20], [0, 0, 0]],
    [[2, -9, 36], [13, -5, 17], [16, -11, 25], [0, 0, 0]],
    [[1, -9, 34], [8, -5, 13], [10, -7, 19], [0, 0, 0]],
    [[1, -13, 34], [8, -5, 13], [11, -10, 19], [0, 0, 0]],
    [[1, -8, 32], [8, -5, 13], [2, -6, 15], [0, 0, 0]],
    [[1, -8, 32], [8, -5, 13], [13, -12, 16], [0, 0, 0]],
    [[0, -9, 33], [8, -5, 13], [14, -8, 18], [0, 0, 0]],
    [[0, -11, 33], [8, -5, 13], [15, -6, 19], [0, 0, 0]],
    [[0, -16, 32], [8, -5, 13], [9, -8, 29], [0, 0, 0]],
];

#[derive(Clone)]
pub struct SpriteTexture {
    pub texture: Texture2D,
    pub zoom: u8,
}

impl SpriteTexture {
    pub fn width(&self) -> f32 {
        self.texture.width() / f32::from(self.zoom)
    }

    pub fn height(&self) -> f32 {
        self.texture.height() / f32::from(self.zoom)
    }
}

pub struct AssetStore {
    pub zoom_level: u8,
    pub low_graphics: bool,
    pub hd_icons: bool,
    pub server_data_dir: Option<PathBuf>,
    pub unity_resources_dir: Option<PathBuf>,
    pub cache_dir: PathBuf,
    cache_root: PathBuf,
    pub resource_dir: Option<PathBuf>,
    pub revision: u64,
    pub map_version: u8,
    pub icon_versions: Vec<u8>,
    pub bg_versions: Vec<u8>,
    pub parts: Vec<Part>,
    pub small_regions: Vec<SmallAtlasRegion>,
    pub effects: Vec<EffectCharPaint>,
    pub arrows: Vec<ArrowPaint>,
    pub darts: Vec<DartInfo>,
    pub skills: Vec<SkillPaint>,
    pub big_atlases: Vec<Option<GameTexture>>,
    pub icons: HashMap<i32, SpriteTexture>,
    pub missing_icons: HashSet<i32>,
    pub requested_icons: HashSet<i32>,
    pub mob_sprites: HashMap<u8, crate::mob::MobSprite>,
    pub legacy_boss_sprites: HashMap<i16, crate::mob::MobSprite>,
    pub missing_legacy_bosses: HashSet<i16>,
    pub missing_mobs: HashSet<u8>,
    pub requested_mobs: HashSet<u8>,
    pub world_effect_sprites: HashMap<i16, crate::mob::MobSprite>,
    pub world_effect_status_orders: HashMap<i16, Vec<Vec<usize>>>,
    pub missing_world_effects: HashSet<i16>,
    pub requested_world_effects: HashSet<i16>,
    pub frame_images: HashMap<String, crate::named_images::FrameImage>,
    pub missing_frame_images: HashSet<String>,
    pub requested_frame_images: HashSet<String>,
    pub tile_sheets: HashMap<(u8, usize), Texture2D>,
    pub missing_tiles: HashSet<(u8, usize)>,
    pub bg_items: HashMap<i16, SpriteTexture>,
    pub missing_bg_items: HashSet<i16>,
    pub requested_bg_items: HashSet<i16>,
    game_textures: HashMap<String, Option<GameTexture>>,
    backdrop_cache: Option<((i8, i8, u64), [Option<GameTexture>; 5])>,
    async_decode_enabled: bool,
    async_decoder: Option<AsyncPngDecoder>,
    in_flight_decodes: HashSet<DecodeKey>,
    pending_uploads: VecDeque<DecodedImage>,
    lru_clock: u64,
    icon_lru: HashMap<i32, u64>,
    bg_item_lru: HashMap<i16, u64>,
    tile_lru: HashMap<(u8, usize), u64>,
    mob_lru: HashMap<u8, u64>,
    game_texture_lru: HashMap<String, u64>,
}

impl AssetStore {
    #[must_use]
    pub fn discover(zoom_level: u8) -> Self {
        let server_data_dir = find_existing_dir(&[
            "../server/data",
            "server/data",
            "../../server/data",
            "../../../server/data",
        ]);
        let unity_resources_dir = find_existing_dir(&[
            "legacy/CuongBro_Client/Assets/Resources",
            "client/legacy/CuongBro_Client/Assets/Resources",
            "../../legacy/CuongBro_Client/Assets/Resources",
        ]);
        let mut store = Self::standalone(zoom_level, "rms_cache");
        store.server_data_dir = server_data_dir;
        store.unity_resources_dir = unity_resources_dir;
        store.preload_local_update_data();
        store
    }

    pub fn cache_root(&self) -> &Path {
        &self.cache_root
    }

    pub fn standalone(zoom_level: u8, cache_root: impl Into<PathBuf>) -> Self {
        let cache_root = cache_root.into();
        let cache_dir = cache_root.clone();
        let _ = fs::create_dir_all(&cache_dir);
        Self {
            zoom_level: zoom_level.clamp(1, 4),
            low_graphics: false,
            hd_icons: false,
            server_data_dir: None,
            unity_resources_dir: None,
            cache_dir,
            cache_root,
            resource_dir: None,
            revision: 0,
            map_version: 0,
            icon_versions: Vec::new(),
            bg_versions: Vec::new(),
            parts: Vec::new(),
            small_regions: Vec::new(),
            effects: Vec::new(),
            arrows: Vec::new(),
            darts: Vec::new(),
            skills: Vec::new(),
            big_atlases: Vec::new(),
            icons: HashMap::new(),
            missing_icons: HashSet::new(),
            requested_icons: HashSet::new(),
            mob_sprites: HashMap::new(),
            legacy_boss_sprites: HashMap::new(),
            missing_legacy_bosses: HashSet::new(),
            missing_mobs: HashSet::new(),
            requested_mobs: HashSet::new(),
            world_effect_sprites: HashMap::new(),
            world_effect_status_orders: HashMap::new(),
            missing_world_effects: HashSet::new(),
            requested_world_effects: HashSet::new(),
            frame_images: HashMap::new(),
            missing_frame_images: HashSet::new(),
            requested_frame_images: HashSet::new(),
            tile_sheets: HashMap::new(),
            missing_tiles: HashSet::new(),
            bg_items: HashMap::new(),
            missing_bg_items: HashSet::new(),
            requested_bg_items: HashSet::new(),
            game_textures: HashMap::new(),
            backdrop_cache: None,
            async_decode_enabled: false,
            async_decoder: None,
            in_flight_decodes: HashSet::new(),
            pending_uploads: VecDeque::new(),
            lru_clock: 0,
            icon_lru: HashMap::new(),
            bg_item_lru: HashMap::new(),
            tile_lru: HashMap::new(),
            mob_lru: HashMap::new(),
            game_texture_lru: HashMap::new(),
        }
    }

    /// Enables off-thread PNG decoding for dynamic icons, tiles, and background items.
    /// Main thread uploads decoded RGBA buffers via `pump_decoded_textures(budget)`.
    pub fn enable_async_decode(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.async_decode_enabled = true;
            if self.async_decoder.is_none() {
                self.async_decoder = Some(AsyncPngDecoder::spawn());
            }
        }
    }

    pub fn set_hd_icons(&mut self, enabled: bool) {
        if self.hd_icons == enabled {
            return;
        }
        self.hd_icons = enabled;
        self.icons.clear();
        self.icon_lru.clear();
        self.missing_icons.clear();
        self.requested_icons.clear();
        self.frame_images.clear();
        self.missing_frame_images.clear();
        self.requested_frame_images.clear();
        self.in_flight_decodes.clear();
        self.pending_uploads.clear();
        self.revision = self.revision.wrapping_add(1);
    }

    #[must_use]
    pub fn hd_icons_active(&self) -> bool {
        self.hd_icons && self.zoom_level >= 2 && !self.low_graphics
    }

    fn next_lru_tick(&mut self) -> u64 {
        self.lru_clock = self.lru_clock.wrapping_add(1);
        self.lru_clock
    }

    fn submit_async_decode(
        &mut self,
        key: DecodeKey,
        candidates: Vec<DecodeCandidate>,
    ) -> bool {
        if !self.async_decode_enabled || candidates.is_empty() {
            return false;
        }
        if self.in_flight_decodes.contains(&key) {
            return true;
        }
        let decoder = self
            .async_decoder
            .get_or_insert_with(AsyncPngDecoder::spawn);
        let job = DecodeJob {
            key,
            revision: self.revision,
            candidates,
        };
        if decoder.job_tx.try_send(job).is_ok() {
            self.in_flight_decodes.insert(key);
            true
        } else {
            false
        }
    }

    /// Drains decoded RGBA images from the background PNG worker and uploads them to GPU
    /// within a strict frame time `budget` so map transitions stay stutter-free.
    pub fn pump_decoded_textures(&mut self, budget: Duration) -> usize {
        if let Some(decoder) = &self.async_decoder {
            while let Ok(item) = decoder.result_rx.try_recv() {
                self.in_flight_decodes.remove(&item.key);
                if item.revision == self.revision {
                    self.pending_uploads.push_back(item);
                }
            }
        }
        if self.pending_uploads.is_empty() {
            return 0;
        }
        let started = Instant::now();
        let mut uploaded = 0;
        while let Some(item) = self.pending_uploads.pop_front() {
            if item.revision != self.revision {
                continue;
            }
            let tick = self.next_lru_tick();
            match item.key {
                DecodeKey::Icon(id) => {
                    let filter = icon_filter_for_zoom(item.zoom);
                    if let Some(texture) = item
                        .rgba
                        .and_then(|rgba| texture_from_rgba_with_filter(rgba, filter))
                    {
                        self.icons.insert(
                            id,
                            SpriteTexture {
                                texture,
                                zoom: item.zoom,
                            },
                        );
                        self.icon_lru.insert(id, tick);
                        self.missing_icons.remove(&id);
                        uploaded += 1;
                    } else {
                        self.missing_icons.insert(id);
                    }
                }
                DecodeKey::BgItem(id) => {
                    if let Some(texture) = item.rgba.and_then(texture_from_rgba) {
                        self.bg_items.insert(
                            id,
                            SpriteTexture {
                                texture,
                                zoom: item.zoom,
                            },
                        );
                        self.bg_item_lru.insert(id, tick);
                        self.missing_bg_items.remove(&id);
                        uploaded += 1;
                    } else {
                        self.missing_bg_items.insert(id);
                    }
                }
                DecodeKey::Tile(tile_key) => {
                    if let Some(texture) = item.rgba.and_then(texture_from_rgba) {
                        self.tile_sheets.insert(tile_key, texture);
                        self.tile_lru.insert(tile_key, tick);
                        self.missing_tiles.remove(&tile_key);
                        uploaded += 1;
                    } else {
                        self.missing_tiles.insert(tile_key);
                    }
                }
            }
            if uploaded >= 2 && started.elapsed() >= budget {
                break;
            }
        }
        uploaded
    }

    /// Evicts least-recently-used textures when caches exceed bounded RAM ceilings.
    /// Desktop mode keeps wider icon/bg/mob headroom for crowded maps with HD costumes,
    /// while `low_graphics` keeps tighter mobile-friendly ceilings.
    /// Pinned core UI/atlas textures (`mainImage/`, `IconChucNang/`, `img/Big*`) are kept.
    pub fn evict_lru_textures(&mut self) -> usize {
        let (max_icons, target_icons) = if self.low_graphics {
            (MAX_CACHED_ICONS_LOW, TARGET_CACHED_ICONS_LOW)
        } else {
            (MAX_CACHED_ICONS, TARGET_CACHED_ICONS)
        };
        let (max_bg, target_bg) = if self.low_graphics {
            (MAX_CACHED_BG_ITEMS_LOW, TARGET_CACHED_BG_ITEMS_LOW)
        } else {
            (MAX_CACHED_BG_ITEMS, TARGET_CACHED_BG_ITEMS)
        };
        let (max_mobs, target_mobs) = if self.low_graphics {
            (MAX_CACHED_MOBS_LOW, TARGET_CACHED_MOBS_LOW)
        } else {
            (MAX_CACHED_MOBS, TARGET_CACHED_MOBS)
        };
        let mut evicted = 0;
        evicted += evict_lru_map(
            &mut self.icons,
            &mut self.icon_lru,
            max_icons,
            target_icons,
            |_| false,
        );
        evicted += evict_lru_map(
            &mut self.bg_items,
            &mut self.bg_item_lru,
            max_bg,
            target_bg,
            |_| false,
        );
        evicted += evict_lru_map(
            &mut self.tile_sheets,
            &mut self.tile_lru,
            MAX_CACHED_TILES,
            TARGET_CACHED_TILES,
            |_| false,
        );
        evicted += evict_lru_map(
            &mut self.mob_sprites,
            &mut self.mob_lru,
            max_mobs,
            target_mobs,
            |_| false,
        );
        let active_bg = self.backdrop_cache.as_ref().map(|((bg, _, _), _)| *bg);
        evicted += evict_lru_map(
            &mut self.game_textures,
            &mut self.game_texture_lru,
            MAX_CACHED_GAME_TEXTURES,
            TARGET_CACHED_GAME_TEXTURES,
            |name| {
                name.starts_with("mainImage/")
                    || name.starts_with("IconChucNang/")
                    || name.starts_with("img/Big")
                    || active_bg.is_some_and(|bg| name.starts_with(&format!("bg/b{bg}")))
            },
        );
        evicted
    }

    /// Returns `(icons, bg_items, tiles, mobs, pending_async)` cache counts for HUD/diagnostics.
    #[must_use]
    pub fn cache_counts(&self) -> (usize, usize, usize, usize, usize) {
        (
            self.icons.len(),
            self.bg_items.len(),
            self.tile_sheets.len(),
            self.mob_sprites.len(),
            self.in_flight_decodes.len() + self.pending_uploads.len(),
        )
    }

    pub fn configure_server(&mut self, host: &str, port: u16) {
        let directory = crate::resource_cache::server_cache_directory(&self.cache_root, host, port);
        if self.cache_dir == directory {
            return;
        }
        self.cache_dir = directory;
        let _ = fs::create_dir_all(&self.cache_dir);
        self.parts.clear();
        self.small_regions.clear();
        self.effects.clear();
        self.arrows.clear();
        self.darts.clear();
        self.skills.clear();
        self.icon_versions.clear();
        self.bg_versions.clear();
        self.map_version = 0;
        let current = crate::resource_cache::current_directory(&self.cache_dir, self.zoom_level);
        self.install_resources(current);
        self.preload_local_update_data();
    }

    pub fn install_resources(&mut self, directory: Option<PathBuf>) {
        self.resource_dir = directory;
        self.game_textures.clear();
        self.big_atlases.clear();
        self.tile_sheets.clear();
        self.missing_tiles.clear();
        self.icons.clear();
        self.bg_items.clear();
        self.missing_icons.clear();
        self.requested_icons.clear();
        self.missing_bg_items.clear();
        self.requested_bg_items.clear();
        self.mob_sprites.clear();
        self.legacy_boss_sprites.clear();
        self.missing_legacy_bosses.clear();
        self.world_effect_sprites.clear();
        self.world_effect_status_orders.clear();
        self.missing_world_effects.clear();
        self.requested_world_effects.clear();
        self.frame_images.clear();
        self.missing_frame_images.clear();
        self.requested_frame_images.clear();
        self.missing_mobs.clear();
        self.requested_mobs.clear();
        self.backdrop_cache = None;
        self.in_flight_decodes.clear();
        self.pending_uploads.clear();
        self.icon_lru.clear();
        self.bg_item_lru.clear();
        self.tile_lru.clear();
        self.mob_lru.clear();
        self.game_texture_lru.clear();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn reset_pending_requests(&mut self) {
        self.requested_frame_images.clear();
        self.requested_world_effects.clear();
        self.requested_icons.clear();
        self.requested_bg_items.clear();
        self.requested_mobs.clear();
    }

    pub fn store_mob_template(&mut self, payload: &[u8]) -> Result<(), ProtocolError> {
        let sprite = crate::mob::MobSprite::from_packet(payload, self.zoom_level)?;
        let id = sprite.template_id;
        self.mob_sprites.insert(id, sprite);
        let tick = self.next_lru_tick();
        self.mob_lru.insert(id, tick);
        self.missing_mobs.remove(&id);
        self.requested_mobs.remove(&id);
        Ok(())
    }

    pub fn get_or_load_mob(&mut self, id: u8) -> Option<&mut crate::mob::MobSprite> {
        if !self.mob_sprites.contains_key(&id) && !self.missing_mobs.contains(&id) {
            let local = self.server_data_dir.as_ref().and_then(|root| {
                fs::read(root.join(format!("mob/x{}/{id}", self.zoom_level))).ok()
            });
            if let Some(bytes) = local {
                let mut payload = Vec::with_capacity(bytes.len() + 1);
                payload.push(id);
                payload.extend_from_slice(&bytes);
                let _ = self.store_mob_template(&payload);
            }
            if !self.mob_sprites.contains_key(&id) {
                self.missing_mobs.insert(id);
            }
        }
        if self.mob_sprites.contains_key(&id) {
            let tick = self.next_lru_tick();
            self.mob_lru.insert(id, tick);
        }
        self.mob_sprites.get_mut(&id)
    }

    pub fn take_missing_mob_request(&mut self, id: u8) -> bool {
        self.missing_mobs.contains(&id) && self.requested_mobs.insert(id)
    }

    pub fn take_missing_bg_item_request(&mut self, id: i16) -> bool {
        id >= 0 && self.missing_bg_items.contains(&id) && self.requested_bg_items.insert(id)
    }

    pub fn get_skill(&self, id: i16) -> Option<&SkillPaint> {
        if id < 0 {
            return None;
        }
        let idx = id as usize;
        if idx < self.skills.len() && self.skills[idx].id == id {
            return Some(&self.skills[idx]);
        }
        self.skills.iter().find(|s| s.id == id)
    }

    pub fn get_effect(&self, id: i16) -> Option<&EffectCharPaint> {
        if id <= 0 {
            return None;
        }
        let idx = (id - 1) as usize;
        if let Some(eff) = self.effects.get(idx).filter(|eff| eff.id_ef == id) {
            return Some(eff);
        }
        self.effects.iter().find(|e| e.id_ef == id)
    }

    pub fn get_arrow(&self, id: i16) -> Option<&ArrowPaint> {
        if id <= 0 {
            return None;
        }
        let idx = (id - 1) as usize;
        if let Some(arr) = self.arrows.get(idx).filter(|arr| arr.id == id) {
            return Some(arr);
        }
        self.arrows.iter().find(|a| a.id == id)
    }

    pub fn get_dart(&self, id: usize) -> Option<&DartInfo> {
        self.darts.get(id)
    }

    pub fn preload_local_update_data(&mut self) {
        let data_dir = self.server_data_dir.clone();
        if self.parts.is_empty() {
            if let Some(bytes) = fs::read(self.cache_dir.join("NR_part"))
                .ok()
                .or_else(|| fs::read(data_dir.as_ref()?.join("update_data/part")).ok())
            {
                if let Ok(parts) = parse_parts(&bytes) {
                    self.parts = parts;
                }
            }
        }
        if self.small_regions.is_empty() {
            if let Some(bytes) = fs::read(self.cache_dir.join("NR_image"))
                .ok()
                .or_else(|| fs::read(data_dir.as_ref()?.join("update_data/image")).ok())
            {
                if let Ok(regions) = parse_small_image_table(&bytes) {
                    self.small_regions = regions;
                }
            }
        }
        if self.effects.is_empty() {
            if let Some(bytes) = fs::read(self.cache_dir.join("NR_effect"))
                .ok()
                .or_else(|| fs::read(data_dir.as_ref()?.join("update_data/effect")).ok())
            {
                if let Ok(effects) = parse_effects(&bytes) {
                    self.effects = effects;
                }
            }
        }
        if self.arrows.is_empty() {
            if let Some(bytes) = fs::read(self.cache_dir.join("NR_arrow"))
                .ok()
                .or_else(|| fs::read(data_dir.as_ref()?.join("update_data/arrow")).ok())
            {
                if let Ok(arrows) = parse_arrows(&bytes) {
                    self.arrows = arrows;
                }
            }
        }
        if self.darts.is_empty() {
            if let Some(bytes) = fs::read(self.cache_dir.join("NR_dart"))
                .ok()
                .or_else(|| fs::read(data_dir.as_ref()?.join("update_data/dart")).ok())
            {
                if let Ok(darts) = parse_darts(&bytes) {
                    self.darts = darts;
                }
            }
        }
        if self.skills.is_empty() {
            if let Some(bytes) = fs::read(self.cache_dir.join("NR_skill"))
                .ok()
                .or_else(|| fs::read(data_dir.as_ref()?.join("update_data/skill")).ok())
            {
                if let Ok(skills) = parse_skills(&bytes) {
                    self.skills = skills;
                }
            }
        }
    }

    /// Returns cached parallax backdrop layers `[0..count]` for `(bg_id, variant)` without
    /// per-frame `String` formatting or `HashMap` lookups.
    pub fn backdrop_layers(
        &mut self,
        bg_id: i8,
        variant: i8,
        count: usize,
    ) -> [Option<GameTexture>; 5] {
        let key = (bg_id, variant, self.revision);
        if let Some((cached_key, layers)) = &self.backdrop_cache {
            if *cached_key == key {
                return layers.clone();
            }
        }
        let mut layers: [Option<GameTexture>; 5] = [None, None, None, None, None];
        for (index, slot) in layers.iter_mut().enumerate().take(count.min(5)) {
            let normal = format!("bg/b{bg_id}{index}");
            *slot = if variant != 0 {
                self.game_texture(&format!("{normal}-{variant}"))
                    .or_else(|| self.game_texture(&normal))
            } else {
                self.game_texture(&normal)
            };
        }
        self.backdrop_cache = Some((key, layers.clone()));
        layers
    }

    pub fn load_font_bytes(&self) -> Option<Vec<u8>> {
        Some(game_ui_font_bytes().to_vec())
    }

    pub fn load_font(&self) -> Option<Font> {
        load_ttf_linear(game_ui_font_bytes()).or_else(|| load_ttf_linear(FALLBACK_UI_FONT))
    }

    pub(crate) fn load_ui_font(&self, _bold: bool) -> Option<(Font, u16, f32)> {
        self.load_font().map(|font| (font, 9, 1.0))
    }

    pub fn load_sound_bytes(&self, id: u8) -> Option<Vec<u8>> {
        if let Some(bytes) = crate::bootstrap_assets::get(&format!("sound/{id}.wav")) {
            return Some(bytes.to_vec());
        }
        if let Some(unity) = &self.unity_resources_dir {
            let path = unity.join("res").join("sound").join(format!("{id}.wav"));
            if let Ok(bytes) = fs::read(path) {
                return Some(bytes);
            }
        }
        if let Some(root) = &self.resource_dir {
            let path = root.join("sound").join(format!("{id}.wav"));
            if let Ok(bytes) = fs::read(path) {
                return Some(bytes);
            }
        }
        None
    }

    pub fn load_music_bytes(&self, id: u8) -> Option<Vec<u8>> {
        if let Some(bytes) = crate::bootstrap_assets::get(&format!("music/{id}.wav")) {
            return Some(bytes.to_vec());
        }
        if let Some(unity) = &self.unity_resources_dir {
            let path = unity.join("res").join("music").join(format!("{id}.wav"));
            if let Ok(bytes) = fs::read(path) {
                return Some(bytes);
            }
        }
        if let Some(root) = &self.resource_dir {
            let path = root.join("music").join(format!("{id}.wav"));
            if let Ok(bytes) = fs::read(path) {
                return Some(bytes);
            }
        }
        None
    }

    fn zoom_fallbacks(&self) -> ([u8; 3], usize) {
        let z = self.zoom_level.max(1);
        match z {
            1 => ([1, 0, 0], 1),
            2 => ([2, 1, 0], 2),
            _ => ([z, 2, 1], 3),
        }
    }

    fn game_texture_zooms(&self, name: &str) -> ([u8; 4], usize) {
        if uses_ui_resource_zoom(name) {
            ([UI_RESOURCE_ZOOM, 3, 2, 1], 4)
        } else {
            let ([first, second, third], len) = self.zoom_fallbacks();
            ([first, second, third, 0], len)
        }
    }

    fn game_texture_path_at_zoom(&self, name: &str, zoom: u8) -> Option<PathBuf> {
        let basename = name.rsplit('/').next()?;
        let in_flat_directory = |root: &Path| {
            // Radar uses bare numbers. Flat resource caches do not identify the folder.
            if name.starts_with("radar/") {
                return None;
            }
            [root.join(basename), root.join(format!("{basename}.png"))]
                .into_iter()
                .find(|path| fs::is_file(path))
        };
        if zoom == self.zoom_level
            && let Some(cache_path) = self.resource_dir.as_deref().and_then(in_flat_directory)
        {
            return Some(cache_path);
        }
        let relative = format!("res/x{zoom}");
        if let Some(data) = &self.server_data_dir
            && let Some(local_path) = in_flat_directory(&data.join(&relative))
        {
            return Some(local_path);
        }
        self.unity_resources_dir
            .as_ref()
            .map(|root| root.join(relative).join(format!("{name}.png")))
            .filter(|path| fs::is_file(path))
    }

    pub fn game_texture_path(&self, name: &str) -> Option<(PathBuf, u8)> {
        let (zooms, len) = self.game_texture_zooms(name);
        zooms[..len].iter().find_map(|&zoom| {
            self.game_texture_path_at_zoom(name, zoom)
                .map(|path| (path, zoom))
        })
    }

    fn decode_game_texture(&self, name: &str) -> Option<(image::RgbaImage, u8)> {
        let decode = |bytes: &[u8]| {
            let decoded = image::load_from_memory(bytes).ok()?.to_rgba8();
            (decoded.width() > 0 && decoded.height() > 0).then_some(decoded)
        };
        // Menu artwork keeps its own zoom even when the world uses x1 resources.
        if let Some(ui) = name.strip_prefix("mod/") {
            let bytes: &[u8] = if ui == "icons" {
                include_bytes!("../assets/mod-icons.png")
            } else if ui == "launchers" {
                include_bytes!("../assets/menu-launchers.png")
            } else {
                crate::bootstrap_assets::get(&format!("res/x4/{ui}.png"))?
            };
            return Some((decode(bytes)?, UI_RESOURCE_ZOOM));
        }
        let (zooms, len) = self.game_texture_zooms(name);
        for &zoom in &zooms[..len] {
            if let Some(decoded) = self
                .game_texture_path_at_zoom(name, zoom)
                .and_then(|path| fs::read(path).ok())
                .and_then(|bytes| decode(&bytes))
                .or_else(|| {
                    crate::bootstrap_assets::get(&format!("res/x{zoom}/{name}.png"))
                        .and_then(decode)
                })
            {
                return Some((decoded, zoom));
            }
        }
        None
    }

    pub fn game_texture(&mut self, name: &str) -> Option<GameTexture> {
        if let Some(texture) = self.game_textures.get(name).cloned() {
            let tick = self.next_lru_tick();
            self.game_texture_lru.insert(name.to_owned(), tick);
            return texture;
        }
        let loaded = self.decode_game_texture(name).and_then(|(decoded, zoom)| {
            let mid_x = decoded.width() / 2;
            let top_px = decoded.get_pixel(mid_x, 0).0;
            let bottom_px = decoded.get_pixel(mid_x, decoded.height() - 1).0;
            let top_color = Color::from_rgba(top_px[0], top_px[1], top_px[2], top_px[3]);
            let bottom_color =
                Color::from_rgba(bottom_px[0], bottom_px[1], bottom_px[2], bottom_px[3]);
            let texture = if name.starts_with("mod/") {
                texture_from_rgba_with_filter(decoded, FilterMode::Linear)?
            } else {
                texture_from_rgba(decoded)?
            };
            Some(GameTexture {
                top_color,
                bottom_color,
                texture,
                zoom,
            })
        });
        self.game_textures.insert(name.to_owned(), loaded.clone());
        let tick = self.next_lru_tick();
        self.game_texture_lru.insert(name.to_owned(), tick);
        loaded
    }

    fn ensure_big_atlases(&mut self) {
        if !self.big_atlases.is_empty() {
            return;
        }
        for idx in 0..5 {
            let name = format!("Big{idx}");
            let tex = self.game_texture(&format!("img/{name}"));
            self.big_atlases.push(tex);
        }
    }

    pub fn get_or_load_small_image(&mut self, id: i16) -> Option<SmallImageSprite> {
        if id <= 0 {
            return None;
        }
        if let Some(region) = self.small_regions.get(id as usize).copied() {
            self.ensure_big_atlases();
            if let Some(Some(atlas)) = self.big_atlases.get(usize::from(region.atlas_index)) {
                if region.fits_atlas(atlas.texture.width(), atlas.texture.height(), atlas.zoom) {
                    let zoom = f32::from(atlas.zoom);
                    return Some(SmallImageSprite {
                        texture: atlas.texture.clone(),
                        source: Rect::new(
                            f32::from(region.x) * zoom,
                            f32::from(region.y) * zoom,
                            f32::from(region.w) * zoom,
                            f32::from(region.h) * zoom,
                        ),
                        width: f32::from(region.w),
                        height: f32::from(region.h),
                    });
                }
            }
        }
        let image = self.get_or_load_icon(i32::from(id))?;
        Some(SmallImageSprite {
            source: Rect::new(0.0, 0.0, image.texture.width(), image.texture.height()),
            width: image.width(),
            height: image.height(),
            texture: image.texture,
        })
    }

    pub fn ingest_update_data_sections(
        &mut self,
        dart_bytes: &[u8],
        arrow_bytes: &[u8],
        effect_bytes: &[u8],
        image_bytes: &[u8],
        part_bytes: &[u8],
        skill_bytes: &[u8],
    ) -> Result<(), ProtocolError> {
        if !dart_bytes.is_empty() {
            self.darts = parse_darts(dart_bytes)?;
            let _ = fs::write(self.cache_dir.join("NR_dart"), dart_bytes);
        }
        if !arrow_bytes.is_empty() {
            self.arrows = parse_arrows(arrow_bytes)?;
            let _ = fs::write(self.cache_dir.join("NR_arrow"), arrow_bytes);
        }
        if !effect_bytes.is_empty() {
            self.effects = parse_effects(effect_bytes)?;
            let _ = fs::write(self.cache_dir.join("NR_effect"), effect_bytes);
        }
        if !image_bytes.is_empty() {
            self.small_regions = parse_small_image_table(image_bytes)?;
            let _ = fs::write(self.cache_dir.join("NR_image"), image_bytes);
        }
        if !part_bytes.is_empty() {
            self.parts = parse_parts(part_bytes)?;
            let _ = fs::write(self.cache_dir.join("NR_part"), part_bytes);
        }
        if !skill_bytes.is_empty() {
            self.skills = parse_skills(skill_bytes)?;
            let _ = fs::write(self.cache_dir.join("NR_skill"), skill_bytes);
        }
        Ok(())
    }

    pub fn store_icon_bytes(&mut self, id: i32, png_bytes: &[u8]) {
        self.store_icon_bytes_with_zoom(id, png_bytes, self.zoom_level);
    }

    pub fn store_icon_bytes_with_zoom(&mut self, id: i32, png_bytes: &[u8], zoom: u8) {
        let zoom = zoom.clamp(1, 4);
        self.icons.remove(&id);
        self.icon_lru.remove(&id);
        self.in_flight_decodes.remove(&DecodeKey::Icon(id));
        self.requested_icons.remove(&id);
        self.missing_icons.remove(&id);
        let cache_file = self.cache_dir.join(format!("x{zoom}_icon_{id}.png"));
        let _ = fs::write(cache_file, png_bytes);
        if let Some(version) = usize::try_from(id)
            .ok()
            .and_then(|index| self.icon_versions.get(index))
        {
            let _ = fs::write(
                self.cache_dir.join(format!("x{zoom}_icon_{id}.version")),
                [*version],
            );
            let _ = fs::write(
                self.cache_dir.join(format!("hd_icon_{id}.meta")),
                [zoom, 1, *version],
            );
        } else {
            let _ = fs::write(
                self.cache_dir.join(format!("hd_icon_{id}.meta")),
                [zoom, 0, 0],
            );
        }
    }

    pub fn store_bg_item_bytes(&mut self, id: i16, png_bytes: &[u8]) {
        self.bg_items.remove(&id);
        self.bg_item_lru.remove(&id);
        self.in_flight_decodes.remove(&DecodeKey::BgItem(id));
        self.requested_bg_items.remove(&id);
        self.missing_bg_items.remove(&id);
        let cache_file = self
            .cache_dir
            .join(format!("x{}_bg_{id}.png", self.zoom_level));
        let _ = fs::write(cache_file, png_bytes);
        if let Some(version) = usize::try_from(id)
            .ok()
            .and_then(|index| self.bg_versions.get(index))
        {
            let _ = fs::write(
                self.cache_dir
                    .join(format!("x{}_bg_{id}.version", self.zoom_level)),
                [*version],
            );
        }
    }

    pub fn set_asset_versions(&mut self, background: bool, versions: Vec<u8>) {
        if background {
            if self.bg_versions != versions {
                self.bg_items.clear();
                self.missing_bg_items.clear();
                self.requested_bg_items.clear();
            }
            self.bg_versions = versions;
        } else {
            if self.icon_versions != versions {
                self.icons.clear();
                self.missing_icons.clear();
                self.requested_icons.clear();
            }
            self.icon_versions = versions;
        }
    }

    fn cached_image_current(&self, kind: &str, id: i32, zoom: u8) -> bool {
        let versions = if kind == "icon" {
            &self.icon_versions
        } else {
            &self.bg_versions
        };
        let Some(expected) = usize::try_from(id)
            .ok()
            .and_then(|index| versions.get(index))
        else {
            return true;
        };
        fs::read(self.cache_dir.join(format!("x{zoom}_{kind}_{id}.version")))
            .is_ok_and(|bytes| bytes == [*expected])
    }

    fn hd_cached_icon_path(&self, id: i32) -> Option<(PathBuf, u8)> {
        let meta = fs::read(self.cache_dir.join(format!("hd_icon_{id}.meta"))).ok()?;
        if meta.len() != 3 {
            return None;
        }
        let zoom = meta[0];
        if !(1..=4).contains(&zoom) {
            return None;
        }
        if let Some(expected) = usize::try_from(id)
            .ok()
            .and_then(|index| self.icon_versions.get(index))
        {
            if meta[1] != 1 || meta[2] != *expected {
                return None;
            }
        }
        Some((self.cache_dir.join(format!("x{zoom}_icon_{id}.png")), zoom))
    }

    pub fn icon_paths(&self, id: i32) -> Vec<(PathBuf, u8)> {
        if self.hd_icons_active() {
            let mut paths = Vec::with_capacity(10);
            if let Some(cached) = self.hd_cached_icon_path(id) {
                paths.push(cached);
            } else if self.cached_image_current("icon", id, 4) {
                paths.push((self.cache_dir.join(format!("x4_icon_{id}.png")), 4));
            }
            for zoom in [4_u8, 3, 2, 1] {
                if let Some(data_dir) = &self.server_data_dir {
                    paths.push((
                        data_dir
                            .join("icon")
                            .join(format!("x{zoom}"))
                            .join(format!("{id}.png")),
                        zoom,
                    ));
                }
                if let Some(unity) = &self.unity_resources_dir {
                    paths.push((
                        unity
                            .join("res")
                            .join(format!("x{zoom}"))
                            .join("smallimage")
                            .join(format!("Small{id}.png")),
                        zoom,
                    ));
                }
            }
            return paths;
        }
        let (zooms, zoom_len) = self.zoom_fallbacks();
        let mut paths = Vec::with_capacity(zoom_len * 3);
        for &zoom in &zooms[..zoom_len] {
            if self.cached_image_current("icon", id, zoom) {
                paths.push((self.cache_dir.join(format!("x{zoom}_icon_{id}.png")), zoom));
            }
            if let Some(data_dir) = &self.server_data_dir {
                paths.push((
                    data_dir
                        .join("icon")
                        .join(format!("x{zoom}"))
                        .join(format!("{id}.png")),
                    zoom,
                ));
            }
            if let Some(unity) = &self.unity_resources_dir {
                paths.push((
                    unity
                        .join("res")
                        .join(format!("x{zoom}"))
                        .join("smallimage")
                        .join(format!("Small{id}.png")),
                    zoom,
                ));
            }
        }
        paths
    }

    fn icon_decode_candidates(&self, id: i32) -> Vec<DecodeCandidate> {
        let expected_version = usize::try_from(id)
            .ok()
            .and_then(|index| self.icon_versions.get(index).copied());
        if self.hd_icons_active() {
            let mut candidates = Vec::with_capacity(10);
            candidates.push(DecodeCandidate::HdMetaCache {
                cache_dir: self.cache_dir.clone(),
                icon_id: id,
                expected_version,
            });
            candidates.push(DecodeCandidate::VersionedCache {
                image_path: self.cache_dir.join(format!("x4_icon_{id}.png")),
                version_path: self.cache_dir.join(format!("x4_icon_{id}.version")),
                expected_version,
                zoom: 4,
            });
            for zoom in [4_u8, 3, 2, 1] {
                if let Some(data_dir) = &self.server_data_dir {
                    candidates.push(DecodeCandidate::File(
                        data_dir
                            .join("icon")
                            .join(format!("x{zoom}"))
                            .join(format!("{id}.png")),
                        zoom,
                    ));
                }
                if let Some(unity) = &self.unity_resources_dir {
                    candidates.push(DecodeCandidate::File(
                        unity
                            .join("res")
                            .join(format!("x{zoom}"))
                            .join("smallimage")
                            .join(format!("Small{id}.png")),
                        zoom,
                    ));
                }
            }
            return candidates;
        }
        let (zooms, zoom_len) = self.zoom_fallbacks();
        let mut candidates = Vec::with_capacity(zoom_len * 3);
        for &zoom in &zooms[..zoom_len] {
            candidates.push(DecodeCandidate::VersionedCache {
                image_path: self.cache_dir.join(format!("x{zoom}_icon_{id}.png")),
                version_path: self.cache_dir.join(format!("x{zoom}_icon_{id}.version")),
                expected_version,
                zoom,
            });
            if let Some(data_dir) = &self.server_data_dir {
                candidates.push(DecodeCandidate::File(
                    data_dir
                        .join("icon")
                        .join(format!("x{zoom}"))
                        .join(format!("{id}.png")),
                    zoom,
                ));
            }
            if let Some(unity) = &self.unity_resources_dir {
                candidates.push(DecodeCandidate::File(
                    unity
                        .join("res")
                        .join(format!("x{zoom}"))
                        .join("smallimage")
                        .join(format!("Small{id}.png")),
                    zoom,
                ));
            }
        }
        candidates
    }

    pub fn get_or_load_icon(&mut self, id: i32) -> Option<SpriteTexture> {
        if id <= 0 || self.missing_icons.contains(&id) {
            return None;
        }
        if let Some(image) = self.icons.get(&id).cloned() {
            let tick = self.next_lru_tick();
            self.icon_lru.insert(id, tick);
            return Some(image);
        }
        if self.async_decode_enabled {
            let key = DecodeKey::Icon(id);
            if self.in_flight_decodes.contains(&key) {
                return None;
            }
            let candidates = self.icon_decode_candidates(id);
            if candidates.is_empty() {
                self.missing_icons.insert(id);
            } else {
                let _ = self.submit_async_decode(key, candidates);
            }
            return None;
        }
        for (path, zoom) in self.icon_paths(id) {
            if let Ok(bytes) = fs::read(path) {
                if let Some(texture) =
                    decode_png_texture_with_filter(&bytes, icon_filter_for_zoom(zoom))
                {
                    let image = SpriteTexture { texture, zoom };
                    let tick = self.next_lru_tick();
                    self.icons.insert(id, image.clone());
                    self.icon_lru.insert(id, tick);
                    return Some(image);
                }
            }
        }
        self.missing_icons.insert(id);
        None
    }

    pub fn take_missing_icon_request(&mut self, id: i32) -> bool {
        if id > 0 && self.missing_icons.contains(&id) && !self.requested_icons.contains(&id) {
            self.requested_icons.insert(id);
            true
        } else {
            false
        }
    }

    pub fn get_or_load_tile(&mut self, tile_id: u8, tile_index_1based: usize) -> Option<Texture2D> {
        if tile_id == 0 || tile_index_1based == 0 {
            return None;
        }
        let key = (tile_id, tile_index_1based);
        if self.missing_tiles.contains(&key) {
            return None;
        }
        if let Some(tex) = self.tile_sheets.get(&key).cloned() {
            let tick = self.next_lru_tick();
            self.tile_lru.insert(key, tick);
            return Some(tex);
        }
        let mut paths = Vec::with_capacity(8);
        if let Some(root) = &self.resource_dir {
            paths.push(root.join(format!("{tile_id}${tile_index_1based}")));
            paths.push(root.join(format!("{tile_id}${tile_index_1based}.png")));
        }
        if let Some(data_dir) = &self.server_data_dir {
            let (zooms, zoom_len) = self.zoom_fallbacks();
            for &zoom in &zooms[..zoom_len] {
                paths.push(
                    data_dir
                        .join("res")
                        .join(format!("x{zoom}"))
                        .join(format!("{tile_id}${tile_index_1based}")),
                );
                paths.push(
                    data_dir
                        .join("res")
                        .join(format!("x{zoom}"))
                        .join(format!("{tile_id}${tile_index_1based}.png")),
                );
            }
        }
        paths.push(
            self.cache_dir
                .join(format!("x{}{tile_id}${tile_index_1based}", self.zoom_level)),
        );
        if let Some(unity) = &self.unity_resources_dir {
            let padded = if tile_index_1based >= 10 {
                format!("t_{tile_index_1based}.png")
            } else {
                format!("t_0{tile_index_1based}.png")
            };
            paths.push(
                unity
                    .join("res")
                    .join("x1")
                    .join("t")
                    .join(tile_id.to_string())
                    .join(padded),
            );
        }

        if self.async_decode_enabled {
            let dkey = DecodeKey::Tile(key);
            if self.in_flight_decodes.contains(&dkey) {
                return None;
            }
            let candidates: Vec<DecodeCandidate> = paths
                .into_iter()
                .map(|p| DecodeCandidate::File(p, self.zoom_level))
                .collect();
            if candidates.is_empty() {
                self.missing_tiles.insert(key);
            } else {
                let _ = self.submit_async_decode(dkey, candidates);
            }
            return None;
        }

        for path in paths {
            if let Ok(bytes) = fs::read(path) {
                if let Some(tex) = decode_png_texture(&bytes) {
                    let tick = self.next_lru_tick();
                    self.tile_sheets.insert(key, tex.clone());
                    self.tile_lru.insert(key, tick);
                    return Some(tex);
                }
            }
        }
        self.missing_tiles.insert(key);
        None
    }

    pub fn has_bg_item_file(&self, image_id: i16) -> bool {
        if image_id < 0 {
            return false;
        }
        if fs::is_file(
            self.cache_dir
                .join(format!("x{}_bg_{image_id}.png", self.zoom_level)),
        )
            && self.cached_image_current("bg", i32::from(image_id), self.zoom_level)
        {
            return true;
        }
        if let Some(data_dir) = &self.server_data_dir {
            let (zooms, zoom_len) = self.zoom_fallbacks();
            for &zoom in &zooms[..zoom_len] {
                let folder = data_dir.join("item_bg_temp").join(format!("x{zoom}"));
                if fs::is_file(folder.join(format!("{image_id}.png")))
                    || fs::is_file(folder.join(image_id.to_string()))
                {
                    return true;
                }
            }
        }
        false
    }

    pub fn get_or_load_bg_item(&mut self, image_id: i16) -> Option<SpriteTexture> {
        if image_id < 0 || self.missing_bg_items.contains(&image_id) {
            return None;
        }
        if let Some(image) = self.bg_items.get(&image_id).cloned() {
            let tick = self.next_lru_tick();
            self.bg_item_lru.insert(image_id, tick);
            return Some(image);
        }
        if self.async_decode_enabled {
            let dkey = DecodeKey::BgItem(image_id);
            if self.in_flight_decodes.contains(&dkey) {
                return None;
            }
            let expected_version = usize::try_from(image_id)
                .ok()
                .and_then(|index| self.bg_versions.get(index).copied());
            let (zooms, zoom_len) = self.zoom_fallbacks();
            let mut candidates = Vec::with_capacity(zoom_len * 3);
            for &zoom in &zooms[..zoom_len] {
                candidates.push(DecodeCandidate::VersionedCache {
                    image_path: self.cache_dir.join(format!("x{zoom}_bg_{image_id}.png")),
                    version_path: self.cache_dir.join(format!("x{zoom}_bg_{image_id}.version")),
                    expected_version,
                    zoom,
                });
                if let Some(data_dir) = &self.server_data_dir {
                    let directory = data_dir.join("item_bg_temp").join(format!("x{zoom}"));
                    candidates.push(DecodeCandidate::File(
                        directory.join(format!("{image_id}.png")),
                        zoom,
                    ));
                    candidates.push(DecodeCandidate::File(
                        directory.join(image_id.to_string()),
                        zoom,
                    ));
                }
            }
            if candidates.is_empty() {
                self.missing_bg_items.insert(image_id);
            } else {
                let _ = self.submit_async_decode(dkey, candidates);
            }
            return None;
        }
        let (zooms, zoom_len) = self.zoom_fallbacks();
        let mut paths = Vec::with_capacity(zoom_len * 3);
        for &zoom in &zooms[..zoom_len] {
            if self.cached_image_current("bg", i32::from(image_id), zoom) {
                paths.push((
                    self.cache_dir.join(format!("x{zoom}_bg_{image_id}.png")),
                    zoom,
                ));
            }
            if let Some(data_dir) = &self.server_data_dir {
                let directory = data_dir.join("item_bg_temp").join(format!("x{zoom}"));
                paths.push((directory.join(format!("{image_id}.png")), zoom));
                paths.push((directory.join(image_id.to_string()), zoom));
            }
        }
        for (path, zoom) in paths {
            if let Ok(bytes) = fs::read(path) {
                if let Some(texture) = decode_png_texture(&bytes) {
                    let image = SpriteTexture { texture, zoom };
                    let tick = self.next_lru_tick();
                    self.bg_items.insert(image_id, image.clone());
                    self.bg_item_lru.insert(image_id, tick);
                    return Some(image);
                }
            }
        }
        self.missing_bg_items.insert(image_id);
        None
    }

    pub fn load_local_tile_set_info(&self) -> Option<Vec<u8>> {
        fs::read(self.cache_dir.join("tile_set_info"))
            .ok()
            .or_else(|| fs::read(self.server_data_dir.as_ref()?.join("map/tile_set_info")).ok())
    }

    pub fn load_local_tile_map_data(&self, map_id: i32) -> Option<Vec<u8>> {
        if let Ok(bytes) = fs::read(self.map_grid_path(map_id)) {
            return Some(bytes);
        }
        if let Some(data_dir) = &self.server_data_dir {
            let path = data_dir
                .join("map")
                .join("tile_map_data")
                .join(map_id.to_string());
            if let Ok(bytes) = fs::read(path) {
                return Some(bytes);
            }
        }
        if let Some(unity) = &self.unity_resources_dir {
            let path = unity
                .join("res")
                .join("mymap")
                .join(format!("{map_id}.bytes"));
            if let Ok(bytes) = fs::read(path) {
                return Some(bytes);
            }
        }
        None
    }

    fn map_grid_path(&self, map_id: i32) -> PathBuf {
        self.cache_dir
            .join("maps")
            .join(format!("v{}", self.map_version))
            .join(format!("{map_id}.bin"))
    }

    pub fn store_map_grid(&self, map_id: i32, bytes: &[u8]) {
        let path = self.map_grid_path(map_id);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, bytes);
    }
}

pub fn parse_parts(bytes: &[u8]) -> Result<Vec<Part>, ProtocolError> {
    let mut reader = MessageReader::new(bytes);
    let count = usize::from(reader.read_u16()?);
    let mut parts = Vec::with_capacity(count);
    for _ in 0..count {
        let part_type = reader.read_u8()?;
        let image_len = match part_type {
            0 => 3,
            1 => 17,
            2 => 14,
            3 => 2,
            _ => 0,
        };
        let mut images = Vec::with_capacity(image_len);
        for _ in 0..image_len {
            images.push(PartImage {
                id: reader.read_i16()?,
                dx: reader.read_i8()?,
                dy: reader.read_i8()?,
            });
        }
        parts.push(Part { part_type, images });
    }
    Ok(parts)
}

pub fn parse_small_image_table(bytes: &[u8]) -> Result<Vec<SmallAtlasRegion>, ProtocolError> {
    let mut reader = MessageReader::new(bytes);
    let count = usize::from(reader.read_u16()?);
    let mut regions = Vec::with_capacity(count);
    for _ in 0..count {
        regions.push(SmallAtlasRegion {
            atlas_index: reader.read_u8()?,
            x: reader.read_i16()?,
            y: reader.read_i16()?,
            w: reader.read_i16()?,
            h: reader.read_i16()?,
        });
    }
    Ok(regions)
}

pub fn parse_effects(bytes: &[u8]) -> Result<Vec<EffectCharPaint>, ProtocolError> {
    let mut reader = MessageReader::new(bytes);
    let count = usize::from(reader.read_u16()?);
    let mut effects = Vec::with_capacity(count);
    for _ in 0..count {
        let id_ef = reader.read_i16()?;
        let info_len = usize::from(reader.read_u8()?);
        let mut arr_ef_info = Vec::with_capacity(info_len);
        for _ in 0..info_len {
            arr_ef_info.push(EffectInfoPaint {
                id_img: reader.read_i16()?,
                dx: reader.read_i8()?,
                dy: reader.read_i8()?,
            });
        }
        effects.push(EffectCharPaint { id_ef, arr_ef_info });
    }
    Ok(effects)
}

pub fn parse_arrows(bytes: &[u8]) -> Result<Vec<ArrowPaint>, ProtocolError> {
    let mut reader = MessageReader::new(bytes);
    let count = usize::from(reader.read_u16()?);
    let mut arrows = Vec::with_capacity(count);
    for _ in 0..count {
        arrows.push(ArrowPaint {
            id: reader.read_i16()?,
            img_id: [reader.read_i16()?, reader.read_i16()?, reader.read_i16()?],
        });
    }
    Ok(arrows)
}

pub fn parse_darts(bytes: &[u8]) -> Result<Vec<DartInfo>, ProtocolError> {
    let mut reader = MessageReader::new(bytes);
    let count = usize::from(reader.read_u16()?);
    let mut darts = Vec::with_capacity(count);
    for _ in 0..count {
        let id = reader.read_i16()?;
        let n_update = reader.read_i16()?;
        let va = i32::from(reader.read_i16()?) * 256;
        let xd_percent = reader.read_i16()?;

        let tail_len = usize::try_from(reader.read_i16()?).unwrap_or(0);
        let mut tail = Vec::with_capacity(tail_len);
        for _ in 0..tail_len {
            tail.push(reader.read_i16()?);
        }

        let tail_border_len = usize::try_from(reader.read_i16()?).unwrap_or(0);
        let mut tail_border = Vec::with_capacity(tail_border_len);
        for _ in 0..tail_border_len {
            tail_border.push(reader.read_i16()?);
        }

        let xd1_len = usize::try_from(reader.read_i16()?).unwrap_or(0);
        let mut xd1 = Vec::with_capacity(xd1_len);
        for _ in 0..xd1_len {
            xd1.push(reader.read_i16()?);
        }

        let xd2_len = usize::try_from(reader.read_i16()?).unwrap_or(0);
        let mut xd2 = Vec::with_capacity(xd2_len);
        for _ in 0..xd2_len {
            xd2.push(reader.read_i16()?);
        }

        let head_len = usize::try_from(reader.read_i16()?).unwrap_or(0);
        let mut head = Vec::with_capacity(head_len);
        for _ in 0..head_len {
            let sub_len = usize::try_from(reader.read_i16()?).unwrap_or(0);
            let mut sub = Vec::with_capacity(sub_len);
            for _ in 0..sub_len {
                sub.push(reader.read_i16()?);
            }
            head.push(sub);
        }

        let head_border_len = usize::try_from(reader.read_i16()?).unwrap_or(0);
        let mut head_border = Vec::with_capacity(head_border_len);
        for _ in 0..head_border_len {
            let sub_len = usize::try_from(reader.read_i16()?).unwrap_or(0);
            let mut sub = Vec::with_capacity(sub_len);
            for _ in 0..sub_len {
                sub.push(reader.read_i16()?);
            }
            head_border.push(sub);
        }

        darts.push(DartInfo {
            id,
            n_update,
            va,
            xd_percent,
            tail,
            tail_border,
            xd1,
            xd2,
            head,
            head_border,
        });
    }
    Ok(darts)
}

pub fn parse_skills(bytes: &[u8]) -> Result<Vec<SkillPaint>, ProtocolError> {
    let mut reader = MessageReader::new(bytes);
    let count = usize::from(reader.read_u16()?);
    let mut raw_skills = Vec::with_capacity(count);
    let mut max_id = 0i16;
    for _ in 0..count {
        let mut id = reader.read_i16()?;
        if id == 1111 {
            id = (count as i16) - 1;
        }
        if id > max_id {
            max_id = id;
        }
        let mut effect_happen_on_mob = reader.read_i16()?;
        if effect_happen_on_mob <= 0 {
            effect_happen_on_mob = 80;
        }
        let num_eff = reader.read_u8()?;

        let stand_len = usize::from(reader.read_u8()?);
        let mut skill_stand = Vec::with_capacity(stand_len);
        for _ in 0..stand_len {
            skill_stand.push(SkillInfoPaint {
                status: reader.read_i8()?,
                eff_s0_id: reader.read_i16()?,
                e0dx: reader.read_i16()?,
                e0dy: reader.read_i16()?,
                eff_s1_id: reader.read_i16()?,
                e1dx: reader.read_i16()?,
                e1dy: reader.read_i16()?,
                eff_s2_id: reader.read_i16()?,
                e2dx: reader.read_i16()?,
                e2dy: reader.read_i16()?,
                arrow_id: reader.read_i16()?,
                adx: reader.read_i16()?,
                ady: reader.read_i16()?,
            });
        }

        let fly_len = usize::from(reader.read_u8()?);
        let mut skill_fly = Vec::with_capacity(fly_len);
        for _ in 0..fly_len {
            skill_fly.push(SkillInfoPaint {
                status: reader.read_i8()?,
                eff_s0_id: reader.read_i16()?,
                e0dx: reader.read_i16()?,
                e0dy: reader.read_i16()?,
                eff_s1_id: reader.read_i16()?,
                e1dx: reader.read_i16()?,
                e1dy: reader.read_i16()?,
                eff_s2_id: reader.read_i16()?,
                e2dx: reader.read_i16()?,
                e2dy: reader.read_i16()?,
                arrow_id: reader.read_i16()?,
                adx: reader.read_i16()?,
                ady: reader.read_i16()?,
            });
        }

        raw_skills.push(SkillPaint {
            id,
            effect_happen_on_mob,
            num_eff,
            skill_stand,
            skill_fly,
        });
    }

    let target_len = (usize::try_from(max_id).unwrap_or(0) + 1).max(count);
    let mut skills = vec![SkillPaint::default(); target_len];
    for skill in raw_skills {
        let Ok(idx) = usize::try_from(skill.id) else {
            continue;
        };
        if idx < skills.len() {
            skills[idx] = skill;
        } else {
            skills.push(skill);
        }
    }
    Ok(skills)
}

fn icon_filter_for_zoom(zoom: u8) -> FilterMode {
    if zoom >= 4 {
        FilterMode::Linear
    } else {
        FilterMode::Nearest
    }
}

pub fn texture_from_rgba_with_filter(
    decoded: image::RgbaImage,
    filter: FilterMode,
) -> Option<Texture2D> {
    let width = u16::try_from(decoded.width()).ok()?;
    let height = u16::try_from(decoded.height()).ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    let mq_img = Image {
        bytes: decoded.into_raw(),
        width,
        height,
    };
    let texture = Texture2D::from_image(&mq_img);
    texture.set_filter(filter);
    Some(texture)
}

pub fn texture_from_rgba(decoded: image::RgbaImage) -> Option<Texture2D> {
    texture_from_rgba_with_filter(decoded, FilterMode::Nearest)
}

pub fn decode_png_texture_with_filter(bytes: &[u8], filter: FilterMode) -> Option<Texture2D> {
    let decoded = image::load_from_memory(bytes).ok()?.to_rgba8();
    texture_from_rgba_with_filter(decoded, filter)
}

pub fn decode_png_texture(bytes: &[u8]) -> Option<Texture2D> {
    decode_png_texture_with_filter(bytes, FilterMode::Nearest)
}

fn find_existing_dir(candidates: &[&str]) -> Option<PathBuf> {
    for candidate in candidates {
        let path = Path::new(candidate);
        if fs::is_dir(path) {
            return Some(path.to_path_buf());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_sentinels_and_invalid_rectangles_fall_back_to_dynamic_icons() {
        let valid = SmallAtlasRegion {
            atlas_index: 0,
            x: 94,
            y: 68,
            w: 24,
            h: 20,
        };
        assert!(valid.fits_atlas(512.0, 512.0, 2));
        for invalid in [
            SmallAtlasRegion { x: 256, ..valid },
            SmallAtlasRegion { y: 256, ..valid },
            SmallAtlasRegion { w: 256, ..valid },
            SmallAtlasRegion { h: 256, ..valid },
            SmallAtlasRegion { x: -1, ..valid },
            SmallAtlasRegion { y: -1, ..valid },
            SmallAtlasRegion { w: 0, ..valid },
            SmallAtlasRegion { h: -1, ..valid },
        ] {
            assert!(!invalid.fits_atlas(2048.0, 2048.0, 2), "{invalid:?}");
        }
        assert!(!valid.fits_atlas(200.0, 512.0, 2));
        assert!(!valid.fits_atlas(512.0, 170.0, 2));
    }

    #[test]
    fn nonframed_small_images_can_use_original_atlas_four() {
        let region = SmallAtlasRegion {
            atlas_index: 4,
            x: 10,
            y: 20,
            w: 20,
            h: 30,
        };
        assert!(region.fits_atlas(512.0, 512.0, 2));
        assert!(region.fits_atlas(256.0, 256.0, 1));
        assert!(!region.fits_atlas(256.0, 150.0, 4));
    }

    #[test]
    fn requested_native_icon_resolution_precedes_lower_resolution_fallbacks() {
        let assets = AssetStore::discover(3);
        let paths = assets.icon_paths(1);
        let first_fallback = paths.iter().position(|(_, zoom)| *zoom == 2).unwrap();
        assert!(first_fallback > 0);
        assert!(paths[..first_fallback].iter().all(|(_, zoom)| *zoom == 3));
        if assets.unity_resources_dir.is_some() {
            assert!(
                paths[..first_fallback]
                    .iter()
                    .any(|(path, _)| path.to_string_lossy().contains("Small1.png"))
            );
        }
    }

    #[test]
    fn resolves_original_ui_and_background_resources_without_a_graphics_context() {
        let store = AssetStore::discover(2);
        if store.server_data_dir.is_none() || store.unity_resources_dir.is_none() {
            return;
        }
        for (name, target_zoom) in [
            ("mainImage/myTexture2dpanel", 4),
            ("mainImage/myTexture2dskill", 4),
            ("mainImage/myTexture2dimgPopup", 4),
            ("mainImage/btn0left", 4),
            ("IconChucNang/tuido", 4),
            ("bg/b03", 2),
        ] {
            let (path, zoom) = store
                .game_texture_path(name)
                .unwrap_or_else(|| panic!("missing resource: {name}"));
            assert_eq!(zoom, target_zoom);
            let bytes = fs::read(path).unwrap();
            assert!(
                image::load_from_memory(&bytes).is_ok(),
                "invalid PNG: {name}"
            );
        }
    }

    #[test]
    fn mod_menu_has_its_icons_and_scenery_in_a_standalone_x1_client() {
        let store = AssetStore::standalone(1, "target/mod-menu-assets");
        let (atlas, zoom) = store.decode_game_texture("mod/icons").unwrap();
        assert_eq!(zoom, UI_RESOURCE_ZOOM);
        assert_eq!(atlas.dimensions(), (8 * 96, 8 * 96));
        let (launchers, zoom) = store.decode_game_texture("mod/launchers").unwrap();
        assert_eq!((launchers.dimensions(), zoom), ((768, 192), UI_RESOURCE_ZOOM));
        for layer in ["00", "02", "11", "20", "21", "22", "24", "30", "31", "32", "41", "42", "43", "80", "82", "83"] {
            let name = format!("mod/bg/b{layer}");
            assert_eq!(store.decode_game_texture(&name).unwrap().1, UI_RESOURCE_ZOOM);
        }
    }

    #[test]
    fn standalone_radar_uses_the_original_x4_sheets_even_with_numeric_cache_files() {
        let mut store = AssetStore::standalone(4, "target/radar-ui-test");
        let cache = store.cache_root().to_owned();
        let unrelated = crate::bootstrap_assets::get("res/x4/mainimage/star.png").unwrap();
        fs::write(cache.join("0.png"), unrelated).unwrap();
        store.resource_dir = Some(cache);
        for index in 0..24 {
            let (image, zoom) = store.decode_game_texture(&format!("radar/{index}")).unwrap();
            assert_eq!(zoom, 4);
            match index {
                0 => assert_eq!(image.dimensions(), (800, 876)),
                3 => assert_eq!(image.dimensions(), (120, 240)),
                17 => assert_eq!(image.dimensions(), (112, 112 * 9)),
                18 => assert_eq!(image.dimensions(), (488, 348)),
                23 => assert_eq!(image.dimensions(), (44, 44 * 6)),
                _ => {}
            }
        }
    }

    #[test]
    fn standalone_uses_bundled_x4_ui_before_lower_resolution_cache_files() {
        let mut store = AssetStore::standalone(2, "target/ui-zoom-test");
        store.resource_dir = Some(PathBuf::from("target/ui-zoom-test"));
        let menu = "mainImage/myTexture2dimgPopup";
        let cached = store.resource_dir.as_ref().unwrap().join("myTexture2dimgPopup");
        let x2 = crate::bootstrap_assets::get("res/x2/mainimage/mytexture2dimgpopup.png").unwrap();
        fs::write(&cached, x2).unwrap();

        let (decoded, zoom) = store.decode_game_texture(menu).unwrap();
        let x2 = image::load_from_memory(x2).unwrap();
        assert_eq!(zoom, UI_RESOURCE_ZOOM);
        assert_eq!((decoded.width(), decoded.height()), (x2.width() * 2, x2.height() * 2));
        assert_eq!(store.decode_game_texture("bg/b03").unwrap().1, 2);
        let (atlas, zoom) = store.decode_game_texture("img/Big0").unwrap();
        assert_eq!(zoom, UI_RESOURCE_ZOOM);
        assert_eq!((atlas.width(), atlas.height()), (1020, 1020));
    }

    #[test]
    fn loads_local_server_part_and_image_tables_when_present() {
        let store = AssetStore::discover(2);
        if store.server_data_dir.is_some() {
            assert!(
                !store.parts.is_empty(),
                "parts should load from data/update_data/part"
            );
            assert!(
                !store.small_regions.is_empty(),
                "small_regions should load from data/update_data/image"
            );
            assert!(store.load_local_tile_set_info().is_some());
            assert!(store.load_local_tile_map_data(0).is_some());
        }
    }

    #[test]
    fn missing_tile_negative_cache_records_absent_tiles_and_clears_on_reload() {
        let mut store = AssetStore::discover(2);
        // Tile set 255 / tile index 9999 does not exist on disk.
        assert!(store.get_or_load_tile(255, 9999).is_none());
        assert!(store.missing_tiles.contains(&(255, 9999)));
        store.install_resources(None);
        assert!(store.missing_tiles.is_empty());
    }

    #[test]
    fn lru_eviction_removes_oldest_unpinned_entries_down_to_target() {
        let mut map: HashMap<String, u32> = HashMap::new();
        let mut lru: HashMap<String, u64> = HashMap::new();
        for i in 0..10_u32 {
            let key = if i < 2 {
                format!("mainImage/pinned_{i}")
            } else {
                format!("bg/tile_{i}")
            };
            map.insert(key.clone(), i);
            lru.insert(key, u64::from(i));
        }
        let evicted = evict_lru_map(&mut map, &mut lru, 6, 4, |k| k.starts_with("mainImage/"));
        assert_eq!(evicted, 6);
        assert_eq!(map.len(), 4);
        assert!(map.contains_key("mainImage/pinned_0"));
        assert!(map.contains_key("mainImage/pinned_1"));
        assert!(map.contains_key("bg/tile_8"));
        assert!(map.contains_key("bg/tile_9"));
    }

    #[test]
    fn async_png_decoder_decodes_valid_png_off_thread_and_handles_missing() {
        let tmp_dir =
            std::env::temp_dir().join(format!("nro_async_png_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);
        let png_path = tmp_dir.join("sample.png");
        let img = image::RgbaImage::from_pixel(4, 3, image::Rgba([255, 128, 0, 255]));
        img.save(&png_path).unwrap();

        let decoder = AsyncPngDecoder::spawn();
        decoder
            .job_tx
            .send(DecodeJob {
                key: DecodeKey::Icon(42),
                revision: 7,
                candidates: vec![DecodeCandidate::File(png_path.clone(), 2)],
            })
            .unwrap();
        let res = decoder
            .result_rx
            .recv_timeout(Duration::from_secs(3))
            .unwrap();
        assert_eq!(res.key, DecodeKey::Icon(42));
        assert_eq!(res.revision, 7);
        assert_eq!(res.zoom, 2);
        let rgba = res.rgba.expect("valid png must decode");
        assert_eq!((rgba.width(), rgba.height()), (4, 3));

        // Verify off-thread HdMetaCache and VersionedCache validation
        let hd_png = tmp_dir.join("x4_icon_77.png");
        img.save(&hd_png).unwrap();
        fs::write(tmp_dir.join("hd_icon_77.meta"), [4_u8, 1, 9]).unwrap();
        assert!(
            read_decode_candidate(DecodeCandidate::HdMetaCache {
                cache_dir: tmp_dir.clone(),
                icon_id: 77,
                expected_version: Some(10),
            })
            .is_none(),
            "stale version must be skipped off-thread"
        );
        let (hd_bytes, hd_zoom) = read_decode_candidate(DecodeCandidate::HdMetaCache {
            cache_dir: tmp_dir.clone(),
            icon_id: 77,
            expected_version: Some(9),
        })
        .expect("matching HD meta must resolve off-thread");
        assert_eq!(hd_zoom, 4);
        assert!(!hd_bytes.is_empty());

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn hd_icons_upgrade_stale_x2_cache_and_preserve_x2_only_fallback() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "nro_hd_icon_cache_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut store = AssetStore::standalone(2, &tmp_dir);
        let mut versions = vec![0_u8; 17_668];
        versions[17_667] = 7;
        versions[9_999] = 3;
        store.set_asset_versions(false, versions.clone());

        // Legacy x2 cache written by an older client before |hdicons existed.
        store.store_icon_bytes(17_667, b"old-x2");
        let _ = fs::remove_file(tmp_dir.join("hd_icon_17667.meta"));

        store.set_hd_icons(true);
        // Stale x2 file must NOT block upgrading to x4.
        assert!(
            store
                .icon_paths(17_667)
                .into_iter()
                .all(|(p, _)| !p.is_file()),
            "stale x2 cache should trigger a one-time HD icon fetch"
        );

        // Storing an x4 HD icon caches it at zoom 4.
        store.store_icon_bytes_with_zoom(17_667, b"hd-x4", 4);
        let paths = store.icon_paths(17_667);
        assert_eq!(paths.first().map(|(_, z)| *z), Some(4));
        assert!(paths[0].0.ends_with("x4_icon_17667.png"));
        assert!(paths[0].0.is_file());

        // An icon that only exists at x2 on the server stays cached without re-requesting.
        store.store_icon_bytes_with_zoom(9_999, b"only-x2", 2);
        let fallback_paths = store.icon_paths(9_999);
        assert_eq!(fallback_paths.first().map(|(_, z)| *z), Some(2));
        assert!(fallback_paths[0].0.ends_with("x2_icon_9999.png"));
        assert!(fallback_paths[0].0.is_file());

        // Version bump invalidates the HD cache entry cleanly.
        versions[17_667] = 8;
        store.set_asset_versions(false, versions);
        assert!(
            store
                .icon_paths(17_667)
                .into_iter()
                .all(|(p, _)| !p.is_file()),
            "bumped icon version must invalidate cached hd icon"
        );

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
