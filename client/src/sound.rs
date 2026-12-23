use crate::assets::AssetStore;
use crate::clock::Instant;
use crate::state::GameState;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

const SFX_MIN_REPEAT_GAP: Duration = Duration::from_millis(45);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[repr(u8)]
pub enum SoundId {
    GetItem = 0,
    Move = 1,
    LowPunch = 2,
    LowKick = 3,
    Fly = 4,
    Jump = 5,
    PanelOpen = 6,
    ButtonClose = 7,
    ButtonClick = 8,
    MediumPunch = 9,
    MediumKick = 10,
    PanelClick = 11,
    EatPean = 12,
    OpenDialog = 13,
    NormalKame = 14,
    NamekKame = 15,
    XaydaKame = 16,
    Explode1 = 17,
    Explode2 = 18,
    TraidatKame = 19,
    HpUp = 20,
    Thaiduonghasan = 21,
    Hoisinh = 22,
    Gong = 23,
    Khichay = 24,
    BigExplode = 25,
    NamekLazer = 26,
    NamekCharge = 27,
    RadarClick = 28,
    RadarItem = 29,
    Firework = 30,
    Kamex10_0 = 31,
    Kamex10_1 = 32,
    Destroy0 = 33,
    Destroy1 = 34,
    Mafuba0 = 35,
    Mafuba1 = 36,
    Mafuba2 = 37,
    Destroy2 = 38,
}

impl SoundId {
    #[must_use]
    pub const fn file_index(self) -> u8 {
        match self {
            Self::Jump => 1,
            _ => self as u8,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[repr(u8)]
pub enum MusicId {
    AirShip = 0,
    Rain = 1,
    TaitaoNangLuong = 2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundEvent {
    Sfx(SoundId, f32),
    Music(MusicId, f32, bool),
    StopMusic(Option<MusicId>),
    StopAll,
}

#[derive(Clone, Debug)]
pub struct SoundManager {
    pub enabled: bool,
    pub bgm_volume: f32,
    pub sfx_volume: f32,
    pub events: Vec<SoundEvent>,
    pub history: VecDeque<SoundEvent>,
    pub active_music: Option<MusicId>,
}

impl Default for SoundManager {
    fn default() -> Self {
        Self {
            enabled: crate::rms::load_sound_enabled(),
            bgm_volume: 1.0,
            sfx_volume: 1.0,
            events: Vec::new(),
            history: VecDeque::with_capacity(64),
            active_music: None,
        }
    }
}

impl SoundManager {
    pub fn set_volumes(&mut self, bgm_pct: u8, sfx_pct: u8) {
        self.bgm_volume = f32::from(bgm_pct.min(100)) / 100.0;
        self.sfx_volume = f32::from(sfx_pct.min(100)) / 100.0;
    }

    pub fn clear_transient(&mut self) {
        self.events.clear();
        self.active_music = None;
    }

    pub fn toggle_sound(&mut self) -> bool {
        self.enabled = !self.enabled;
        if !self.enabled {
            self.stop_all();
        }
        crate::rms::save_sound_enabled(self.enabled);
        self.enabled
    }

    pub fn play_sfx(&mut self, id: SoundId, volume: f32) {
        if !self.enabled {
            return;
        }
        let event = SoundEvent::Sfx(id, volume.clamp(0.01, 1.0));
        self.events.push(event);
        if self.history.len() >= 60 {
            self.history.pop_front();
        }
        self.history.push_back(event);
    }

    pub fn play_music(&mut self, id: MusicId, volume: f32, looped: bool) {
        if !self.enabled {
            return;
        }
        self.active_music = Some(id);
        let event = SoundEvent::Music(id, volume.clamp(0.01, 1.0), looped);
        self.events.push(event);
        if self.history.len() >= 60 {
            self.history.pop_front();
        }
        self.history.push_back(event);
    }

    pub fn stop_music(&mut self, id: Option<MusicId>) {
        if self.active_music == id || id.is_none() {
            self.active_music = None;
        }
        self.events.push(SoundEvent::StopMusic(id));
    }

    pub fn stop_all(&mut self) {
        self.active_music = None;
        self.events.push(SoundEvent::StopAll);
    }

    pub fn drain_events(&mut self) -> Vec<SoundEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn char_run(&mut self, monkey: bool, volume: f32) {
        self.play_sfx(
            if monkey {
                SoundId::Khichay
            } else {
                SoundId::Move
            },
            volume,
        );
    }

    pub fn char_jump(&mut self) {
        self.play_sfx(SoundId::Move, 0.2);
    }

    pub fn char_fall(&mut self) {
        self.play_sfx(SoundId::Move, 0.1);
    }

    pub fn char_fly(&mut self) {
        self.play_sfx(SoundId::Fly, 0.2);
    }

    pub fn char_punch(&mut self, is_kick: bool, volume: f32, seed: u32) {
        let choice = seed % 3 != 0;
        let id = match (is_kick, choice) {
            (true, true) => SoundId::MediumKick,
            (true, false) => SoundId::LowKick,
            (false, true) => SoundId::MediumPunch,
            (false, false) => SoundId::LowPunch,
        };
        self.play_sfx(id, volume);
    }

    pub fn kame(&mut self, template_id: i16) {
        match template_id {
            1 => self.play_sfx(SoundId::TraidatKame, 1.0),
            3 => self.play_sfx(SoundId::NamekKame, 0.3),
            5 => self.play_sfx(SoundId::XaydaKame, 0.3),
            11 => self.play_sfx(SoundId::NamekLazer, 0.3),
            _ => {}
        }
    }

    pub fn mob_kame(&mut self, dart_type: i8) {
        self.play_sfx(
            if dart_type == 13 {
                SoundId::NormalKame
            } else {
                SoundId::XaydaKame
            },
            0.1,
        );
    }

    pub fn explode_1(&mut self) {
        self.play_sfx(SoundId::Explode1, 0.5);
    }

    pub fn big_explode(&mut self) {
        self.play_sfx(SoundId::BigExplode, 0.5);
    }

    pub fn thaiduonghasan(&mut self) {
        self.play_sfx(SoundId::Thaiduonghasan, 0.5);
    }

    pub fn hoisinh(&mut self) {
        self.play_sfx(SoundId::Hoisinh, 0.5);
    }

    pub fn gong(&mut self) {
        self.play_sfx(SoundId::Gong, 0.2);
    }

    pub fn namek_charge(&mut self) {
        self.play_sfx(SoundId::NamekCharge, 0.3);
    }

    pub fn eat_pean(&mut self) {
        self.play_sfx(SoundId::EatPean, 0.5);
    }

    pub fn get_item(&mut self) {
        self.play_sfx(SoundId::GetItem, 0.3);
    }

    pub fn panel_open(&mut self) {
        self.play_sfx(SoundId::PanelOpen, 0.5);
    }

    pub fn button_close(&mut self) {
        self.play_sfx(SoundId::ButtonClose, 0.5);
    }

    pub fn button_click(&mut self) {
        self.play_sfx(SoundId::ButtonClick, 0.5);
    }

    pub fn panel_click(&mut self) {
        self.play_sfx(SoundId::PanelClick, 0.5);
    }

    pub fn open_dialog(&mut self) {
        self.play_sfx(SoundId::OpenDialog, 0.5);
    }

    pub fn hp_up(&mut self) {
        self.play_sfx(SoundId::HpUp, 0.5);
    }
}

pub struct AudioBackend {
    context: Option<quad_snd::AudioContext>,
    sfx: HashMap<SoundId, quad_snd::Sound>,
    music: HashMap<MusicId, (quad_snd::Sound, Option<quad_snd::Playback>)>,
    failed_sfx: HashSet<SoundId>,
    failed_music: HashSet<MusicId>,
    last_sfx_at: HashMap<SoundId, Instant>,
}

impl Default for AudioBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioBackend {
    #[must_use]
    pub fn new() -> Self {
        let context = std::panic::catch_unwind(quad_snd::AudioContext::new).ok();
        Self {
            context,
            sfx: HashMap::new(),
            music: HashMap::new(),
            failed_sfx: HashSet::new(),
            failed_music: HashSet::new(),
            last_sfx_at: HashMap::new(),
        }
    }

    pub fn sync(&mut self, state: &mut GameState, assets: &AssetStore) {
        let bgm_scale = state.sound.bgm_volume.clamp(0.0, 1.0);
        let sfx_scale = state.sound.sfx_volume.clamp(0.0, 1.0);
        let events = state.sound.drain_events();
        let Some(ctx) = &self.context else {
            return;
        };
        let now = Instant::now();
        for event in events {
            match event {
                SoundEvent::Sfx(id, volume) => {
                    let final_vol = volume * sfx_scale;
                    if final_vol <= 0.005 {
                        continue;
                    }
                    if self
                        .last_sfx_at
                        .get(&id)
                        .is_some_and(|prev| now.saturating_duration_since(*prev) < SFX_MIN_REPEAT_GAP)
                    {
                        continue;
                    }
                    self.last_sfx_at.insert(id, now);
                    if !self.sfx.contains_key(&id) && !self.failed_sfx.contains(&id) {
                        if let Some(bytes) = assets.load_sound_bytes(id.file_index()) {
                            let sound = quad_snd::Sound::load(ctx, &bytes);
                            self.sfx.insert(id, sound);
                        } else {
                            self.failed_sfx.insert(id);
                        }
                    }
                    if let Some(sound) = self.sfx.get(&id) {
                        sound.play(
                            ctx,
                            quad_snd::PlaySoundParams {
                                looped: false,
                                volume: final_vol.clamp(0.01, 1.0),
                            },
                        );
                    }
                }
                SoundEvent::Music(id, volume, looped) => {
                    let final_vol = volume * bgm_scale;
                    if final_vol <= 0.005 {
                        continue;
                    }
                    if !self.music.contains_key(&id) && !self.failed_music.contains(&id) {
                        if let Some(bytes) = assets.load_music_bytes(id as u8) {
                            let sound = quad_snd::Sound::load(ctx, &bytes);
                            self.music.insert(id, (sound, None));
                        } else {
                            self.failed_music.insert(id);
                        }
                    }
                    if let Some((sound, playback)) = self.music.get_mut(&id) {
                        if let Some(existing) = playback.take() {
                            existing.stop(ctx);
                        }
                        *playback = Some(sound.play(
                            ctx,
                            quad_snd::PlaySoundParams {
                                looped,
                                volume: final_vol.clamp(0.01, 1.0),
                            },
                        ));
                    }
                }
                SoundEvent::StopMusic(target) => {
                    for (id, (sound, playback)) in self.music.iter_mut() {
                        if target.is_none() || target == Some(*id) {
                            if let Some(playing) = playback.take() {
                                playing.stop(ctx);
                            }
                            sound.stop(ctx);
                        }
                    }
                }
                SoundEvent::StopAll => {
                    for sound in self.sfx.values() {
                        sound.stop(ctx);
                    }
                    for (sound, playback) in self.music.values_mut() {
                        if let Some(playing) = playback.take() {
                            playing.stop(ctx);
                        }
                        sound.stop(ctx);
                    }
                }
            }
        }
    }
}

pub fn sync(state: &mut GameState, _assets: &AssetStore) {
    let _ = state.sound.drain_events();
}

#[cfg(test)]
#[path = "sound_tests.rs"]
mod tests;
