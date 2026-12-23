use super::*;
use nro_domain::LearnedSkill;

#[test]
fn skill_codec_reads_every_field_order_and_preserves_training_state() {
    let fields = [
        "\"template_id\":2",
        "\"point\":7",
        "\"last_used_at_ms\":1792819201880",
        "\"current_level\":6",
    ];
    let expected = vec![LearnedSkill {
        template_id: SkillTemplateId(2),
        point: 7,
        last_used_at_ms: 1_792_819_201_880,
        current_level: 6,
    }];
    for first in 0..4 {
        for second in 0..4 {
            for third in 0..4 {
                for fourth in 0..4 {
                    let mut unique = [first, second, third, fourth];
                    unique.sort_unstable();
                    if unique != [0, 1, 2, 3] {
                        continue;
                    }
                    let json = format!(
                        "[{{ {} }}]",
                        [fields[first], fields[second], fields[third], fields[fourth]].join(", ")
                    );
                    assert_eq!(parse_skills_json(&json), Some(expected.clone()), "{json}");
                }
            }
        }
    }
}

#[test]
fn skill_codec_preserves_player_and_all_pet_slots_through_native_bson_round_trips() {
    let mut document = serde_json::json!({
        "_id": 10000, "account_id": 692, "name": "SkillCodec", "gender": 1,
        "skills": [{"template_id": 2, "point": 7, "last_used_at_ms": 456, "current_level": 6}],
        "pet": {"type_pet": 0, "gender": 1, "name": "Disciple", "power": 37712717170_i64,
            "skills": [
                {"template_id": 0, "point": 1, "last_used_at_ms": 100, "current_level": 0},
                {"template_id": 5, "point": 7, "last_used_at_ms": 200, "current_level": 6},
                {"template_id": 9, "point": 1, "last_used_at_ms": 300, "current_level": 0},
                {"template_id": 12, "point": 1, "last_used_at_ms": 400, "current_level": 0}
            ]}
    });
    for round in 0..5 {
        let bson =
            nro_database::bson::Document::try_from(document.as_object().unwrap().clone()).unwrap();
        let json = nro_database::legacy_json(&bson).unwrap();
        let player = parse_player_line(&json).unwrap();
        assert_eq!(
            player.skills,
            vec![LearnedSkill {
                template_id: SkillTemplateId(2),
                point: 7,
                last_used_at_ms: 456,
                current_level: 6
            }],
            "round {round}"
        );
        let pet = player.pet.as_ref().unwrap();
        assert_eq!(pet.power, 37_712_717_170);
        assert_eq!(
            pet.skills
                .iter()
                .map(|skill| skill.template_id.0)
                .collect::<Vec<_>>(),
            [0, 5, 9, 12],
            "round {round}"
        );
        assert_eq!(
            pet.skills
                .iter()
                .map(|skill| skill.point)
                .collect::<Vec<_>>(),
            [1, 7, 1, 1]
        );
        assert_eq!(
            pet.skills
                .iter()
                .map(|skill| skill.last_used_at_ms)
                .collect::<Vec<_>>(),
            [100, 200, 300, 400]
        );
        assert_eq!(pet.skills[1].current_level, 6);
        document = serde_json::from_str(&crate::encode_player_document(&player)).unwrap();
    }
}

#[test]
fn skill_codec_supports_empty_locked_and_legacy_default_fields() {
    assert_eq!(parse_skills_json("[]"), Some(Vec::new()));
    assert_eq!(
        parse_skills_json(r#"[{"template_id":-1}]"#),
        Some(vec![LearnedSkill {
            template_id: SkillTemplateId(-1),
            point: 0,
            last_used_at_ms: 0,
            current_level: 0,
        }])
    );
    let parsed = parse_skills_json(r#"[{"unknown":"ignored", "current_level":0, "point":1, "template_id":0, "last_used_at_ms":18446744073709551615}]"#).unwrap();
    assert_eq!(parsed[0].last_used_at_ms, u64::MAX);
    assert_eq!(parsed[0].template_id, SkillTemplateId(0));
}

#[test]
fn skill_codec_rejects_malformed_entries_instead_of_silently_erasing_skills() {
    for json in [
        "null",
        "{}",
        "[null]",
        "[1]",
        "[{}]",
        "[{",
        r#"[{"template_id":"0"}]"#,
        r#"[{"template_id":32768}]"#,
        r#"[{"template_id":0,"point":256}]"#,
        r#"[{"template_id":0,"point":-1}]"#,
        r#"[{"template_id":0,"last_used_at_ms":-1}]"#,
        r#"[{"template_id":0,"current_level":32768}]"#,
        r#"[{"template_id":0},null]"#,
    ] {
        assert!(parse_skills_json(json).is_none(), "{json}");
    }
}
