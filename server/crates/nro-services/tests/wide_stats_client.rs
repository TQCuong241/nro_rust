use nro_data::{GameCatalog, SkillLevel, SkillTemplate};
use nro_domain::{
    AccountId, Gender, MapId, MobTemplateId, PetSnapshot, PlayerId, Position, SkillTemplateId,
    ZoneId,
};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use nro_protocol::Message;
use nro_services::{
    advance_pet_progression, encode_pet_base_stats, encode_pet_detail, encode_player_hp,
    encode_player_hp_observer, encode_player_mp, encode_player_stats, encode_targeted_world_update,
};
use nro_world::{WorldEvent, WorldUpdate, ZoneKey};

#[test]
fn wide_stats_unity_contract_preserves_every_boundary_through_two_trillion() {
    let repository = MemoryPlayerRepository::new();
    repository
        .create(&NewPlayer {
            account_id: AccountId(1),
            name: "WideStats".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
    player.equipment.clear();
    let mut catalog = GameCatalog::default();
    for template_id in 0..20 {
        catalog.skills.insert(
            (0, SkillTemplateId(template_id)),
            SkillTemplate {
                class_id: 0,
                id: SkillTemplateId(template_id),
                name: format!("Disciple skill {template_id}"),
                max_point: 7,
                mana_use_type: 0,
                skill_type: 1,
                icon_id: 100 + template_id,
                damage_info: String::new(),
                slot: template_id,
                levels: vec![SkillLevel {
                    skill_id: 1_000 + template_id,
                    point: 1,
                    power_required: 0,
                    mana_use: 1,
                    cooldown_ms: 1_000,
                    dx: 40,
                    dy: 40,
                    max_fight: 1,
                    damage: 100,
                    price: 0,
                    more_info: String::new(),
                }],
            },
        );
    }
    let zone = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut packets = Vec::new();
    let mut repaired_pet = None;
    let mut add = |name: &str, value: i64, version: u16, message: Message| {
        let wide = message.with_wide_stats();
        packets.push(
            serde_json::json!({"name":name,"value":value,"version":version,
            "command":wide.command,"payload":wide.payload.as_ref()}),
        );
    };
    for value in [
        2_147_483_647,
        2_147_483_648,
        3_000_000_000,
        1_999_999_999_999,
        nro_domain::MAX_GAME_VALUE,
    ] {
        player.base_hp = value;
        player.base_mp = value;
        player.base_damage = value;
        player.base_defense = 0;
        player.refresh_derived_vitals_at(0);
        player.hp = value;
        player.mp = value - 1;
        assert_eq!(player.derived_stats().max_hp, value);
        assert_eq!(player.derived_stats().max_mp, value);
        assert_eq!(player.derived_stats().attack, value);
        add("stats", value, 237, encode_player_stats(&player));
        add("hp", value, 237, encode_player_hp(&player));
        add("ki", value, 237, encode_player_mp(&player));
        add(
            "observer_hp",
            value,
            237,
            encode_player_hp_observer(&player),
        );
        let pet = PetSnapshot {
            type_pet: 0,
            gender: 0,
            name: "WidePet".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 1,
            limit_power: 0,
            power: 2_000,
            potential: 9_000_000_000_000_000,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: value,
            base_mp: value,
            base_damage: value,
            base_defense: 0,
            base_critical: 0,
            point_state: Default::default(),
            hp: value,
            mp: value - 1,
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            skills: Vec::new(),
        };
        add("pet_base", value, 237, encode_pet_base_stats(&pet));
        for version in [231, 237, 239] {
            add(
                "pet_detail",
                value,
                version,
                encode_pet_detail(&catalog, &pet, version).unwrap(),
            );
        }
        if value == nro_domain::MAX_GAME_VALUE {
            player.pet = Some(pet.clone());
            let pet = player.pet.as_mut().unwrap();
            pet.power = 37_712_717_170;
            pet.potential = 0;
            let outcome = advance_pet_progression(&catalog, &mut player, 0, 42).unwrap();
            assert_eq!(outcome.skills_unlocked, 4);
            repaired_pet = player.pet.clone();
        }
        for (name, event) in [
            (
                "revive",
                WorldEvent::PlayerRevived {
                    player_id: player.id,
                    zone,
                    hp: value,
                    mp: value - 1,
                    position: Position { x: 120, y: 180 },
                    combat_version: 1,
                },
            ),
            (
                "respawn",
                WorldEvent::MobRespawned {
                    zone,
                    mob_index: 0,
                    template_id: MobTemplateId(0),
                    elite_level: 0,
                    hp: value,
                },
            ),
            (
                "mob_hit",
                WorldEvent::MobDamageReflected {
                    zone,
                    mob_index: 0,
                    damage: value,
                    hp_remaining: value,
                },
            ),
            (
                "mob_heal",
                WorldEvent::MobDamageReflected {
                    zone,
                    mob_index: 0,
                    damage: -value,
                    hp_remaining: value,
                },
            ),
        ] {
            for packet in encode_targeted_world_update(&WorldUpdate {
                recipients: vec![PlayerId(1)],
                event,
            })
            .unwrap()
            {
                add(name, value, 237, packet.message);
            }
        }
    }
    let repaired_pet = repaired_pet.unwrap();
    let pet_skills = repaired_pet
        .skills
        .iter()
        .map(|skill| {
            let (template, level) = catalog
                .skill_level_any_class(skill.template_id, skill.point)
                .unwrap();
            serde_json::json!({"skillId":level.skill_id,"templateId":template.id.0,
            "name":template.name,"iconId":template.icon_id,"point":skill.point})
        })
        .collect::<Vec<_>>();
    for version in [231, 237, 239] {
        add(
            "pet_skills",
            nro_domain::MAX_GAME_VALUE,
            version,
            encode_pet_detail(&catalog, &repaired_pet, version).unwrap(),
        );
    }
    let chat = encode_targeted_world_update(&WorldUpdate {
        recipients: vec![PlayerId(1)],
        event: WorldEvent::PetChat {
            pet_id: PlayerId(-1),
            zone,
            text: "S\u{01b0} ph\u{1ee5} \u{01a1}i cho con \u{0111}\u{1ead}u th\u{1ea7}n nh\u{00e9}"
                .to_owned(),
        },
    })
    .unwrap();
    assert_eq!(chat.len(), 1);
    add("pet_ki_chat", 0, 237, chat[0].message.clone());
    if let Some(directory) = std::env::var_os("NRO_WIDE_STATS_FIXTURE_DIR") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("wide-stats-packets.json"),
            serde_json::to_vec_pretty(
                &serde_json::json!({"packets":packets,"petSkills":pet_skills}),
            )
            .unwrap(),
        )
        .unwrap();
    }
    assert!(packets.len() >= 60);
}
