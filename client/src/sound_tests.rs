use super::*;

#[test]
fn movement_sounds_track_run_jump_fall_and_monkey() {
    let mut manager = SoundManager {
        enabled: true,
        ..Default::default()
    };
    manager.char_run(false, 0.2);
    manager.char_run(true, 0.2);
    manager.char_jump();
    manager.char_fall();
    manager.char_fly();
    let events = manager.drain_events();
    assert_eq!(
        events,
        vec![
            SoundEvent::Sfx(SoundId::Move, 0.2),
            SoundEvent::Sfx(SoundId::Khichay, 0.2),
            SoundEvent::Sfx(SoundId::Move, 0.2),
            SoundEvent::Sfx(SoundId::Move, 0.1),
            SoundEvent::Sfx(SoundId::Fly, 0.2),
        ]
    );
    assert_eq!(SoundId::Jump.file_index(), 1);
}

#[test]
fn combat_punch_kick_and_kame_selection_match_csharp() {
    let mut manager = SoundManager {
        enabled: true,
        ..Default::default()
    };
    manager.char_punch(true, 0.1, 1);
    manager.char_punch(true, 0.1, 3);
    manager.char_punch(false, 0.1, 1);
    manager.char_punch(false, 0.1, 3);
    manager.kame(1);
    manager.kame(3);
    manager.kame(5);
    manager.kame(11);
    manager.mob_kame(13);
    manager.mob_kame(2);
    manager.explode_1();
    manager.big_explode();
    let events = manager.drain_events();
    assert_eq!(
        events,
        vec![
            SoundEvent::Sfx(SoundId::MediumKick, 0.1),
            SoundEvent::Sfx(SoundId::LowKick, 0.1),
            SoundEvent::Sfx(SoundId::MediumPunch, 0.1),
            SoundEvent::Sfx(SoundId::LowPunch, 0.1),
            SoundEvent::Sfx(SoundId::TraidatKame, 1.0),
            SoundEvent::Sfx(SoundId::NamekKame, 0.3),
            SoundEvent::Sfx(SoundId::XaydaKame, 0.3),
            SoundEvent::Sfx(SoundId::NamekLazer, 0.3),
            SoundEvent::Sfx(SoundId::NormalKame, 0.1),
            SoundEvent::Sfx(SoundId::XaydaKame, 0.1),
            SoundEvent::Sfx(SoundId::Explode1, 0.5),
            SoundEvent::Sfx(SoundId::BigExplode, 0.5),
        ]
    );
}

#[test]
fn special_skill_ui_and_ambient_sounds_track_proper_ids() {
    let mut manager = SoundManager {
        enabled: true,
        ..Default::default()
    };
    manager.thaiduonghasan();
    manager.hoisinh();
    manager.gong();
    manager.namek_charge();
    manager.play_sfx(SoundId::Kamex10_0, 0.5);
    manager.play_sfx(SoundId::Kamex10_1, 0.5);
    manager.play_sfx(SoundId::Destroy2, 0.5);
    manager.play_sfx(SoundId::Destroy0, 0.5);
    manager.play_sfx(SoundId::Destroy1, 0.5);
    manager.play_sfx(SoundId::Mafuba2, 0.5);
    manager.play_sfx(SoundId::Mafuba0, 0.5);
    manager.play_sfx(SoundId::Mafuba1, 0.5);
    manager.eat_pean();
    manager.get_item();
    manager.button_click();
    manager.panel_open();
    manager.play_music(MusicId::AirShip, 0.3, false);
    manager.play_music(MusicId::Rain, 0.3, true);
    assert_eq!(manager.active_music, Some(MusicId::Rain));
    manager.stop_music(Some(MusicId::AirShip));
    assert_eq!(manager.active_music, Some(MusicId::Rain));
    manager.stop_all();
    assert_eq!(manager.active_music, None);
    let events = manager.drain_events();
    assert_eq!(events.len(), 20);
    assert_eq!(events[0], SoundEvent::Sfx(SoundId::Thaiduonghasan, 0.5));
    assert_eq!(events[12], SoundEvent::Sfx(SoundId::EatPean, 0.5));
    assert_eq!(events[19], SoundEvent::StopAll);
}

#[test]
fn sound_toggle_suppresses_events_and_restores() {
    let mut manager = SoundManager {
        enabled: true,
        ..Default::default()
    };
    manager.char_jump();
    assert_eq!(manager.events.len(), 1);
    let enabled = manager.toggle_sound();
    assert!(!enabled);
    assert!(!manager.enabled);
    manager.char_jump();
    assert_eq!(manager.events.len(), 2);
    assert_eq!(manager.events.last(), Some(&SoundEvent::StopAll));
    let enabled = manager.toggle_sound();
    assert!(enabled);
    assert!(manager.enabled);
    manager.char_jump();
    assert_eq!(
        manager.events.last(),
        Some(&SoundEvent::Sfx(SoundId::Move, 0.2))
    );
}

#[test]
fn embedded_bootstrap_sounds_have_valid_wav_headers() {
    for id in 0..=38 {
        if id == 5 {
            continue;
        }
        let bytes = crate::bootstrap_assets::get(&format!("sound/{id}.wav"))
            .unwrap_or_else(|| panic!("missing sound {id}.wav"));
        assert_eq!(&bytes[0..4], b"RIFF", "sound {id}");
        assert_eq!(&bytes[8..12], b"WAVE", "sound {id}");
    }
    for id in 0..=2 {
        let bytes = crate::bootstrap_assets::get(&format!("music/{id}.wav"))
            .unwrap_or_else(|| panic!("missing music {id}.wav"));
        assert_eq!(&bytes[0..4], b"RIFF", "music {id}");
        assert_eq!(&bytes[8..12], b"WAVE", "music {id}");
    }
}
