use super::*;
use crate::{
    AccountRecord, AccountRegistrationOutcome, AccountRepository, AdminAccountMutation,
    ConsignmentRecord, ConsignmentRepository, NewPlayer, PersistenceError, PlayerRepository,
    new_player_snapshot,
};
use nro_domain::{
    AccountId, ClanId, FragmentAffix, FragmentQuality, FragmentStat, Gender, IntrinsicState,
    ItemTimeState, MabuEggState, PetSnapshot, PlayerId, PlayerSnapshot, SkillTemplateId,
    TechniqueCore, TechniqueState,
};
use std::fs::{self};
use std::path::{Path, PathBuf};
#[allow(clippy::module_inception)]
mod tests {
    use super::*;
    include!("post_fix_audit.rs");
    include!("rebirth_tests.rs");
    include!("consignment_gold_bar_tests.rs");

    #[test]
    fn fusion_points_document_roundtrip_and_aliases_preserve_java_int_boundaries() {
        let base = test_player(AccountId(1_908), PlayerId(908), "FusionCodec");
        let old = crate::encode_player_document(&base)
            .replace(r#","fusion_points":{"hp":0,"mp":0,"damage":0}"#, "");
        assert_eq!(parse_player_line(&old), Some(base.clone()));
        for value in [i32::MIN, -53, 0, 13, i32::MAX] {
            let mut player = base.clone();
            player.fusion_points = nro_domain::FusionPointBonuses {
                hp: value,
                mp: value.wrapping_neg(),
                damage: value.wrapping_add(1),
            };
            let native = crate::encode_player_document(&player);
            let encoded_points = format!(
                r#"{{"hp":{},"mp":{},"damage":{}}}"#,
                player.fusion_points.hp, player.fusion_points.mp, player.fusion_points.damage
            );
            assert_eq!(
                json_object_slice(&native, r#""fusion_points":"#),
                Some(encoded_points.as_str())
            );
            assert_eq!(parse_player_line(&native), Some(player.clone()));
            let aliases = format!(
                r#"{},"hp_point_fusion":{},"mp_point_fusion":{},"dame_point_fusion":{}}}"#,
                old.trim_end_matches('}'),
                player.fusion_points.hp,
                player.fusion_points.mp,
                player.fusion_points.damage
            );
            assert_eq!(parse_player_line(&aliases), Some(player.clone()));
            let mixed = format!(
                r#"{},"hp_point_fusion":0,"mp_point_fusion":0,"dame_point_fusion":0}}"#,
                native.trim_end_matches('}')
            );
            assert_eq!(parse_player_line(&mixed), Some(player));
        }
        for (native_key, alias) in [
            ("hp", "hp_point_fusion"),
            ("mp", "mp_point_fusion"),
            ("damage", "dame_point_fusion"),
        ] {
            for invalid in [
                "2147483648",
                "-2147483649",
                "1.5",
                "true",
                "null",
                r#""broken""#,
            ] {
                let document = format!(r#"{},"{alias}":{invalid}}}"#, old.trim_end_matches('}'));
                assert!(
                    parse_player_line(&document).is_none(),
                    "invalid {alias}={invalid}"
                );
                let document = crate::encode_player_document(&base).replace(
                    &format!(r#""{native_key}":0"#),
                    &format!(r#""{native_key}":{invalid}"#),
                );
                assert!(
                    parse_player_line(&document).is_none(),
                    "invalid fusion_points.{native_key}={invalid}"
                );
            }
        }
        let nested = format!(
            r#"{},"opaque":{{"hp_point_fusion":99,"mp_point_fusion":99,"dame_point_fusion":99}}}}"#,
            old.trim_end_matches('}')
        );
        assert_eq!(parse_player_line(&nested), Some(base));
        let duplicate = format!(
            r#"{},"hp_point_fusion":1,"hp_point_fusion":2}}"#,
            old.trim_end_matches('}')
        );
        assert!(parse_player_line(&duplicate).is_none());
        let duplicate = format!(
            r#"{},"fusion_points":{{"hp":1,"hp":2}}}}"#,
            old.trim_end_matches('}')
        );
        assert!(parse_player_line(&duplicate).is_none());
        let mut expected = test_player(AccountId(1_908), PlayerId(908), "FusionCodec");
        expected.fusion_points = nro_domain::FusionPointBonuses {
            hp: 7,
            mp: 11,
            damage: 13,
        };
        let nested = old.replacen(
            r#""stats":{"#,
            r#""stats":{"hp_point_fusion":99,"mp_point_fusion":99,"dame_point_fusion":99,"#,
            1,
        );
        let aliases = format!(
            r#"{},"hp_point_fusion":7,"mp_point_fusion":11,"dame_point_fusion":13}}"#,
            nested.trim_end_matches('}')
        );
        assert_eq!(parse_player_line(&aliases), Some(expected.clone()));
        let canonical = format!(
            r#"{},"fusion_points":{{"opaque":{{"hp":99,"mp":99,"damage":99}},"hp":7,"mp":11,"damage":13}}}}"#,
            old.trim_end_matches('}')
        );
        assert_eq!(parse_player_line(&canonical), Some(expected));
    }

    #[test]
    fn fusion_points_cold_journal_reload_preserves_signed_coefficients() {
        let root = test_data_dir("fusion-points-journal");
        fs::create_dir_all(&root).unwrap();
        let mut player = test_player(AccountId(1_909), PlayerId(909), "FusionJournal");
        player.fusion_points = nro_domain::FusionPointBonuses {
            hp: -25,
            mp: 37,
            damage: 53,
        };
        write_player_fixture(&root, &[player.clone()]);
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(
            repo.load_by_account(player.account_id).unwrap(),
            Some(player.clone())
        );
        player.fusion_points = nro_domain::FusionPointBonuses {
            hp: i32::MAX,
            mp: i32::MIN,
            damage: -53,
        };
        player.version = repo.save(&player, 0).unwrap();
        drop(repo);
        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(
            reloaded.load_by_account(player.account_id).unwrap(),
            Some(player)
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fusion_points_minimal_documents_do_not_shadow_identity_vitals_or_legacy_states() {
        let minimal = r#"{"_id":910,"account_id":1910,"name":"FusionMinimal","gender":0,"head":0}"#;
        let baseline = parse_player_line(minimal).unwrap();
        let mut checked = 0;
        let mut mismatches = Vec::new();
        for coefficients in [
            nro_domain::FusionPointBonuses::default(),
            nro_domain::FusionPointBonuses {
                hp: 7,
                mp: 11,
                damage: 13,
            },
            nro_domain::FusionPointBonuses {
                hp: -25,
                mp: 37,
                damage: 53,
            },
            nro_domain::FusionPointBonuses {
                hp: i32::MIN,
                mp: i32::MAX,
                damage: -1,
            },
        ] {
            for extra in [
                "",
                r#","max_hp":99,"max_mp":99,"gold":99,"power":99,"clan_id":99,"intrinsic":{"id":99},"charms":{"strength_until_ms":99}"#,
            ] {
                let document = format!(
                    r#"{},"fusion_points":{{"hp":{},"mp":{},"damage":{}{extra}}}}}"#,
                    minimal.trim_end_matches('}'),
                    coefficients.hp,
                    coefficients.mp,
                    coefficients.damage
                );
                let mut expected = baseline.clone();
                expected.fusion_points = coefficients;
                let actual = parse_player_line(&document);
                if actual != Some(expected) {
                    mismatches.push(format!("case={checked} coefficients={coefficients:?} nested_controls={} actual_vitals={:?}",
                        !extra.is_empty(), actual.as_ref().map(|player| (player.hp, player.max_hp, player.mp, player.max_mp))));
                }
                checked += 1;
            }
        }
        for document in [
            r#"{"fusion_points":{"_id":910,"account_id":1910,"name":"FusionMinimal","hp":7,"mp":11,"damage":13}}"#,
            r#"{"_id":910,"name":"FusionMinimal","fusion_points":{"account_id":1910,"hp":7,"mp":11,"damage":13}}"#,
        ] {
            if parse_player_line(document).is_some() {
                mismatches.push(format!(
                    "case={checked} nested_fusion_state_supplies_missing_owner_identity"
                ));
            }
            checked += 1;
        }
        assert_eq!(checked, 10);
        println!(
            "FUSION_POINTS_DOCUMENT_ISOLATION cases={checked} mismatches={}",
            mismatches.len()
        );
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    }

    #[test]
    fn point_cache_is_transient_in_storage_but_distinguishes_live_snapshots() {
        let mut player = test_player(AccountId(1_905), PlayerId(905), "PointCache");
        player.base_critical = i32::MAX;
        player.pet = Some(PetSnapshot {
            type_pet: 0,
            gender: 2,
            name: "Disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 0,
            limit_power: 0,
            power: 2_000,
            potential: 2_000,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 0,
            base_critical: 0,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 100,
            mp: 100,
            equipment: Vec::new(),
            equipment_capacity: 13,
            equipment_slot_created_at_ms: vec![0; 13],
            skills: vec![nro_domain::LearnedSkill {
                template_id: SkillTemplateId(4),
                point: 1,
                last_used_at_ms: 0,
                current_level: 0,
            }],
        });
        player.setup_clothes();
        player.pet.as_mut().unwrap().setup_clothes();
        player.refresh_derived_vitals_at(0);
        let mut persisted = player.clone();
        persisted.reset_point_calculation_state();
        assert_ne!(player, persisted);
        assert_ne!(player.pet, persisted.pet);
        let document = crate::encode_player_document(&player);
        assert_eq!(document, crate::encode_player_document(&persisted));
        let reloaded = parse_player_line(&document).unwrap();
        assert_eq!(reloaded, persisted);
        assert_ne!(reloaded, player);
        assert_eq!(reloaded.base_critical, i32::MAX);
    }

    #[test]
    fn boss_hunt_native_document_roundtrip_matches_original_int_boundaries() {
        let mut checked = 0;
        for row in include_str!("../../../nro-domain/testdata/boss_hunt_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            if fields[1] != "base" {
                continue;
            }
            let mut player = new_player_snapshot(
                &NewPlayer {
                    account_id: AccountId(1_845),
                    name: "bhmcodec845".to_owned(),
                    gender: Gender::Earth,
                    head: 0,
                },
                PlayerId(845),
            );
            player.event_currency = fields[6].parse().unwrap();
            player.event_points.boss_hunt = fields[4].parse().unwrap();
            player.event_points.fireworks = fields[7].parse().unwrap();
            player.event_points.lucky_money = fields[8].parse().unwrap();
            let encoded = crate::encode_player_document(&player);
            assert_eq!(
                parse_player_line(&encoded),
                Some(player),
                "case={}",
                fields[0]
            );
            checked += 1;
        }
        assert_eq!(checked, 27);
    }

    #[test]
    fn boss_hunt_legacy_column_alias_is_typed_isolated_and_not_shadowed() {
        let mut player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(1_846),
                name: "bhmalias846".to_owned(),
                gender: Gender::Earth,
                head: 0,
            },
            PlayerId(846),
        );
        player.event_currency = 400;
        player.event_points.fireworks = 909;
        player.event_points.lucky_money = 1010;
        let old = crate::encode_player_document(&player).replace(",\"boss_hunt\":0", "");
        for point in [i32::MIN, -1, 0, 40, i32::MAX] {
            let document = format!(
                r#"{},"event_point_boss":{point},"opaque":{{"event_point_boss":999}}}}"#,
                old.trim_end_matches('}')
            );
            let mut expected = player.clone();
            expected.event_points.boss_hunt = point;
            assert_eq!(
                parse_player_line(&document),
                Some(expected),
                "legacy={point}"
            );
        }
        for invalid in [
            "2147483648",
            "-2147483649",
            "1.5",
            "1e1",
            "\"broken\"",
            "false",
            "null",
            "{}",
        ] {
            let document = format!(
                r#"{},"event_point_boss":{invalid}}}"#,
                old.trim_end_matches('}')
            );
            assert!(
                parse_player_line(&document).is_none(),
                "invalid legacy BHM={invalid}"
            );
            let canonical = crate::encode_player_document(&player)
                .replace("\"boss_hunt\":0", &format!("\"boss_hunt\":{invalid}"));
            assert!(
                parse_player_line(&canonical).is_none(),
                "invalid native BHM={invalid}"
            );
        }
        let nested = old.replace(
            "\"fireworks\":909",
            r#""fireworks":909,"opaque":{"boss_hunt":999,"event_point_boss":999}"#,
        );
        assert_eq!(parse_player_line(&nested), Some(player.clone()));
        let duplicate = format!(
            r#"{},"event_point_boss":1,"event_point_boss":2}}"#,
            old.trim_end_matches('}')
        );
        assert!(parse_player_line(&duplicate).is_none());
        let duplicate = crate::encode_player_document(&player)
            .replace("\"boss_hunt\":0", "\"boss_hunt\":1,\"boss_hunt\":2");
        assert!(parse_player_line(&duplicate).is_none());
        player.event_points.boss_hunt = 17;
        let canonical = crate::encode_player_document(&player);
        let document = format!(
            r#"{},"event_point_boss":40}}"#,
            canonical.trim_end_matches('}')
        );
        assert_eq!(parse_player_line(&document), Some(player));
    }

    #[test]
    fn parser_handles_surrogate_pairs_and_nested_fake_keys() {
        let line = r#"{"id":10,"username":"test\"id\":999","name":"\uD83D\uDE00","real_id":42}"#;
        assert_eq!(extract_json_num(line, "\"id\":"), Some(10));
        assert_eq!(
            extract_json_str(line, "\"username\":"),
            Some("test\"id\":999".to_string())
        );
        assert_eq!(extract_json_str(line, "\"name\":"), Some("😀".to_string()));
        assert_eq!(extract_json_num(line, "\"real_id\":"), Some(42));
    }
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_data_dir(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before Unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!("nro-{name}-{}-{unique}", std::process::id()))
    }

    fn write_accounts_for_players(root: &Path, players: &[PlayerSnapshot]) {
        let mut accounts = players
            .iter()
            .map(|player| {
                format!(
                    r#"{{"_id":{},"username":"account{}","password":"secret","ban":0}}"#,
                    player.account_id.0, player.account_id.0
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        if !accounts.is_empty() {
            accounts.push('\n');
        }
        fs::write(root.join("accounts.json"), accounts).unwrap();
    }

    #[test]
    fn admin_json_value_replacement_preserves_neighboring_fields() {
        let mut document =
            r#"{"_id":7,"username":"tester","cash":100,"danap":250,"ban":0}"#.to_owned();
        assert!(replace_json_value(&mut document, r#""cash":"#, "1250"));
        assert!(replace_json_value(&mut document, r#""ban":"#, "1"));
        assert_eq!(extract_json_num(&document, r#""cash":"#), Some(1250));
        assert_eq!(extract_json_num(&document, r#""danap":"#), Some(250));
        assert_eq!(extract_json_num(&document, r#""ban":"#), Some(1));
    }

    fn write_players(root: &Path, players: &[PlayerSnapshot]) {
        let mut contents = players
            .iter()
            .map(crate::encode_player_document)
            .collect::<Vec<_>>()
            .join("\n");
        if !contents.is_empty() {
            contents.push('\n');
        }
        fs::write(root.join(PLAYERS_FILE), contents).unwrap();
    }

    fn write_player_fixture(root: &Path, players: &[PlayerSnapshot]) {
        write_accounts_for_players(root, players);
        write_players(root, players);
    }

    fn player_document_with_raw_fields(player: &PlayerSnapshot, fields: &[(&str, &str)]) -> String {
        crate::nosql_player::encode_player_document_with_raw_fields(player, fields.iter().copied())
    }

    fn write_player_documents(root: &Path, documents: &[String]) {
        let mut contents = documents.join("\n");
        if !contents.is_empty() {
            contents.push('\n');
        }
        fs::write(root.join(PLAYERS_FILE), contents).unwrap();
    }

    fn opaque_fields_for(root: &Path, account_id: AccountId) -> Vec<OpaquePlayerField> {
        read_player_documents(&root.join(PLAYERS_FILE))
            .unwrap()
            .into_iter()
            .find(|document| document.snapshot.account_id == account_id)
            .expect("expected player document")
            .extras
    }

    #[test]
    fn account_active_is_loaded_and_legacy_accounts_default_inactive() {
        for (active_field, expected) in [
            (r#","active":0"#, false),
            (r#","active":1"#, true),
            ("", false),
        ] {
            let document = format!(
                r#"{{"_id":1,"username":"tester","password":"secret","ban":0{active_field}}}"#
            );
            let (account, _) = parse_account_line(&document).expect("valid account document");
            assert_eq!(account.active, expected, "document: {document}");
        }

        assert!(
            parse_account_line(r#"{"_id":1,"username":"tester","password":"secret","active":2}"#)
                .is_none()
        );
    }

    #[test]
    fn account_lookup_normalizes_username_case_consistently() {
        let repo = MongoDbRepository::new(MongoDbConfig::default());
        let account = AccountRecord {
            id: AccountId(7),
            username: "TestUser".to_owned(),
            banned: false,
            active: true,
            is_admin: false,
            vip_level: 0,
        };
        repo.insert_account(account.clone(), "CaseSensitivePassword".to_owned());

        assert_eq!(
            repo.find_by_username("tEsTuSeR").unwrap(),
            Some(account.clone())
        );
        assert_eq!(
            repo.authenticate("TESTUSER", "CaseSensitivePassword")
                .unwrap(),
            Some(account)
        );
        assert_eq!(
            repo.authenticate("testuser", "casesensitivepassword")
                .unwrap(),
            None
        );
    }

    #[test]
    fn web_registration_hashes_password_and_is_visible_to_new_repositories() {
        let root = test_data_dir("account-registration");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join(ACCOUNTS_FILE),
            r#"{"_id":7,"username":"legacy1","password":"Legacy!9","ban":0}"#,
        )
        .unwrap();
        fs::write(root.join(PLAYERS_FILE), "").unwrap();

        let repository = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let outcome = repository
            .register_account("Fighter08", "Secret!99")
            .unwrap();
        assert!(matches!(
            outcome,
            AccountRegistrationOutcome::Created(AccountRecord {
                id: AccountId(8),
                ..
            })
        ));
        assert!(
            repository
                .authenticate("fighter08", "Secret!99")
                .unwrap()
                .is_some()
        );
        assert!(
            repository
                .authenticate("legacy1", "Legacy!9")
                .unwrap()
                .is_some()
        );

        let persisted = fs::read_to_string(root.join(ACCOUNTS_FILE)).unwrap();
        assert!(persisted.contains(r#""username":"Fighter08""#));
        assert!(persisted.contains(r#""password":"$argon2id$"#));
        assert!(!persisted.contains(r#""password":"Secret!99""#));

        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert!(
            reloaded
                .authenticate("FIGHTER08", "Secret!99")
                .unwrap()
                .is_some()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn admin_account_mutation_updates_cash_and_ban_transactionally() {
        let root = test_data_dir("account-admin-mutation");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join(ACCOUNTS_FILE),
            r#"{"_id":7,"username":"tester","password":"secret","ban":0,"active":0,"cash":100,"danap":200,"ip_address":"10.1.2.3"}"#,
        )
        .unwrap();
        fs::write(root.join(PLAYERS_FILE), "").unwrap();
        let repository = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let result = repository
            .admin_mutate_account(
                Some("TESTER"),
                &AdminAccountMutation::AdjustBalance { amount: 50 },
            )
            .unwrap();
        assert_eq!(result.affected, 1);
        assert_eq!(result.cash, Some(150));
        assert_eq!(result.danap, Some(250));
        repository
            .admin_mutate_account(Some("tester"), &AdminAccountMutation::SetBan(true))
            .unwrap();
        let persisted = fs::read_to_string(root.join(ACCOUNTS_FILE)).unwrap();
        assert_eq!(extract_json_num(&persisted, r#""cash":"#), Some(150));
        assert_eq!(extract_json_num(&persisted, r#""ban":"#), Some(1));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn web_registration_rejects_case_insensitive_duplicate_without_rewriting() {
        let root = test_data_dir("account-registration-duplicate");
        fs::create_dir_all(&root).unwrap();
        let original = r#"{"_id":7,"username":"Fighter08","password":"Legacy!9","ban":0}"#;
        fs::write(root.join(ACCOUNTS_FILE), original).unwrap();
        fs::write(root.join(PLAYERS_FILE), "").unwrap();

        let repository = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(
            repository
                .register_account("fighter08", "Another!9")
                .unwrap(),
            AccountRegistrationOutcome::UsernameTaken
        );
        assert_eq!(
            fs::read_to_string(root.join(ACCOUNTS_FILE)).unwrap(),
            original
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn read_json_documents_strips_exactly_one_leading_utf8_bom() {
        let root = test_data_dir("json-bom");
        fs::create_dir_all(&root).unwrap();
        let path = root.join("documents.json");
        fs::write(&path, "\u{feff}{\"_id\":1}\n{\"_id\":2}\n").unwrap();

        assert_eq!(
            read_json_documents(&path).unwrap(),
            vec!["{\"_id\":1}".to_owned(), "{\"_id\":2}".to_owned()]
        );

        fs::write(&path, "\u{feff}\u{feff}{\"_id\":1}\n").unwrap();
        assert!(matches!(
            read_json_documents(&path),
            Err(PersistenceError::InvalidData(_))
        ));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn read_json_documents_rejects_a_truncated_final_document() {
        let root = test_data_dir("truncated-json");
        fs::create_dir_all(&root).unwrap();
        let path = root.join("documents.json");
        fs::write(&path, "{\"_id\":1}\n{\"_id\":2").unwrap();

        let error = read_json_documents(&path).unwrap_err();
        assert!(matches!(error, PersistenceError::InvalidData(_)));
        assert!(error.to_string().contains("truncated or unbalanced"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn read_json_documents_rejects_an_unmatched_closing_brace() {
        let root = test_data_dir("unmatched-json-brace");
        fs::create_dir_all(&root).unwrap();
        let path = root.join("documents.json");
        fs::write(&path, "{\"_id\":1}}\n").unwrap();

        let error = read_json_documents(&path).unwrap_err();
        assert!(matches!(error, PersistenceError::InvalidData(_)));
        assert!(error.to_string().contains("unmatched closing brace"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn read_json_documents_rejects_garbage_and_invalid_array_separators() {
        let root = test_data_dir("invalid-json-separation");
        fs::create_dir_all(&root).unwrap();
        let path = root.join("documents.json");

        for invalid_document in [
            "garbage{\"_id\":1}",
            "{\"_id\":1}garbage",
            "{\"_id\":1}{\"_id\":2}",
            "[{\"_id\":1},]",
            "[{\"_id\":1}{\"_id\":2}]",
            "[1]",
        ] {
            fs::write(&path, invalid_document).unwrap();
            assert!(
                matches!(
                    read_json_documents(&path),
                    Err(PersistenceError::InvalidData(_))
                ),
                "document should be rejected: {invalid_document}"
            );
        }

        fs::write(&path, "[{\"_id\":1},{\"_id\":2}]").unwrap();
        assert_eq!(read_json_documents(&path).unwrap().len(), 2);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn loads_full_player_snapshot_from_json_dir() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        if !data_dir.join("mongodb").join("players.json").is_file() {
            return;
        }
        let player_path = data_dir.join("mongodb").join("players.json");
        let documents = read_json_documents(&player_path).unwrap();
        let document = &documents[0];
        let id = extract_json_num(document, r#""_id":"#).expect("player id");
        let account_id = extract_json_num(document, r#""account_id":"#).expect("player account id");
        let name = extract_json_str(document, r#""name":"#).expect("player name");
        let gender = Gender::try_from(json_number_or(document, r#""gender":"#, 0_i8).unwrap())
            .unwrap_or(Gender::Earth);
        let head = json_number_or(document, r#""head":"#, 0_i16).unwrap();
        let mut snapshot = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(account_id),
                name,
                gender,
                head,
            },
            PlayerId(id),
        );
        assert!(
            parse_player_scalars(document, &mut snapshot).is_some(),
            "player scalar fields"
        );
        assert!(
            parse_player_collections(document, &mut snapshot).is_some(),
            "player collections"
        );
        assert!(
            parse_player_states(document, &mut snapshot).is_some(),
            "player states"
        );
        assert!(
            parse_player_progression(document, &mut snapshot, unix_time_millis()).is_some(),
            "player progression"
        );
        let repo = MongoDbRepository::from_data_dir(&data_dir, MongoDbConfig::default()).unwrap();
        let player = repo
            .load_by_account(AccountId(691))
            .unwrap()
            .expect("expected migrated player account 691");
        assert_eq!(player.id, PlayerId(45));
        assert!(!player.name.is_empty());
        assert!(player.equipment_capacity >= 13);
        assert!(player.inventory_capacity >= 20);
        assert!(player.box_capacity >= 20);
    }

    #[test]
    fn resolves_nested_mongodb_directory() {
        let root = test_data_dir("nested-mongodb");
        let mongo = root.join("mongodb");
        fs::create_dir_all(&mongo).unwrap();
        fs::write(mongo.join("accounts.json"), "").unwrap();
        fs::write(mongo.join("players.json"), "").unwrap();

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(
            repo.data_dir.read().unwrap().as_deref(),
            Some(mongo.as_path())
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn repository_load_rejects_players_for_unknown_accounts() {
        let root = test_data_dir("unknown-player-account");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("accounts.json"),
            r#"{"_id":7,"username":"tester","password":"secret","ban":0}"#,
        )
        .unwrap();
        let player = test_player(AccountId(8), PlayerId(45), "PlayerA");
        fs::write(
            root.join(PLAYERS_FILE),
            format!("{}\n", crate::encode_player_document(&player)),
        )
        .unwrap();

        let error = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap_err();
        assert!(error.to_string().contains("unknown account id 8"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn save_is_written_to_players_json_and_survives_reload() {
        let root = test_data_dir("save-reload");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("accounts.json"),
            r#"{"_id":691,"username":"tester","password":"secret","ban":0}"#,
        )
        .unwrap();
        let mut player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(691),
                name: "Tester".to_owned(),
                gender: Gender::Earth,
                head: 0,
            },
            PlayerId(45),
        );
        player.friends = vec![nro_domain::SocialContact {
            id: PlayerId(46),
            name: "Bulma \"Brief\" \\ VIP".to_owned(),
            head: 101,
            body: 102,
            leg: 103,
            bag: 4,
            power: 4_567_890,
        }];
        player.enemies = vec![nro_domain::SocialContact {
            id: PlayerId(47),
            name: "Tấm 😀".to_owned(),
            head: 201,
            body: 202,
            leg: 203,
            bag: -1,
            power: 9_876_543_210,
        }];
        fs::write(
            root.join("players.json"),
            format!("{}\n", crate::encode_player_document(&player)),
        )
        .unwrap();

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        player = repo
            .load_by_account(AccountId(691))
            .unwrap()
            .expect("seed player should load");
        assert_eq!(player.friends[0].name, "Bulma \"Brief\" \\ VIP");
        assert_eq!(player.enemies[0].name, "Tấm 😀");
        player.gold = 1_234_567;
        player.intrinsic.technique.core = TechniqueCore::Light;
        player.intrinsic.technique.fragments[3].reroll_count = 4;
        player.intrinsic.technique.fragments[3].affixes[2] = FragmentAffix {
            stat: FragmentStat::CriticalChance,
            value: 5,
            quality: FragmentQuality::Purple,
            locked: true,
        };
        let version = repo.save(&player, 0).unwrap();
        assert_eq!(version, 1);

        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let persisted = reloaded.load_by_account(AccountId(691)).unwrap().unwrap();
        let mut expected = player.clone();
        expected.version = 1;
        assert_eq!(persisted, expected);
        let document = fs::read_to_string(root.join(PLAYERS_FILE)).unwrap();
        assert!(document.contains(&format!(
            r#""friends":{}"#,
            crate::encode_social_contacts(&expected.friends)
        )));
        assert!(document.contains(&format!(
            r#""enemies":{}"#,
            crate::encode_social_contacts(&expected.enemies)
        )));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn opaque_java_player_fields_survive_save_and_reload_byte_for_byte() {
        let root = test_data_dir("opaque-player-fields");
        fs::create_dir_all(&root).unwrap();
        let player = test_player(AccountId(691), PlayerId(45), "OpaqueAssets");
        write_accounts_for_players(&root, std::slice::from_ref(&player));
        let raw_fields = [
            (
                "items_box_lucky_round",
                r#"[{"slot":1, "meta":{"label":"A\\nB"}}, [1, 2]]"#,
            ),
            (
                "item_mails_box",
                r#"{"queue":[{"item":"[1,2]","nested":{"ok":true}}]}"#,
            ),
            ("items_daban", r#""escaped \"sale\" \\ path""#),
            ("items_body", r#"[[1,2,{"legacy":true}]]"#),
            ("skills_shortcut", "[1,2,3,4,5,6,7,8,9,10]"),
            ("phaobong", "777"),
            ("lixi", "888"),
            ("baovetaikhoan", "[123,true,456]"),
        ];
        write_player_documents(
            &root,
            &[player_document_with_raw_fields(&player, &raw_fields)],
        );

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let mut live = repo.load_by_account(player.account_id).unwrap().unwrap();
        assert!(live.account_protection_enabled);
        live.gold = 7_654_321;
        repo.save(&live, live.version).unwrap();

        let persisted_extras = opaque_fields_for(&root, player.account_id);
        let expected = raw_fields
            .iter()
            .map(|(name, raw_value)| OpaquePlayerField {
                name: (*name).to_owned(),
                raw_value: (*raw_value).to_owned(),
            })
            .collect::<Vec<_>>();
        assert_eq!(persisted_extras, expected);

        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let reloaded_player = reloaded
            .load_by_account(player.account_id)
            .unwrap()
            .unwrap();
        assert_eq!(reloaded_player.gold, 7_654_321);
        assert!(reloaded_player.account_protection_enabled);
        assert_eq!(opaque_fields_for(&root, player.account_id), expected);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn opaque_nested_keys_cannot_shadow_canonical_player_fields() {
        let root = test_data_dir("opaque-shadow");
        fs::create_dir_all(&root).unwrap();
        let mut player = test_player(AccountId(691), PlayerId(45), "CanonicalPlayer");
        player.gold = 500;
        player.map_id = nro_domain::MapId(7);
        write_accounts_for_players(&root, std::slice::from_ref(&player));
        let shadow_raw = r#"{"_id":999,"account_id":999,"name":"Shadow","gold":1,"map_id":999}"#;
        let canonical = crate::encode_player_document(&player);
        let document = format!(
            r#"{{"shadow_asset":{shadow_raw},{}"#,
            canonical.strip_prefix('{').unwrap()
        );
        fs::write(root.join(PLAYERS_FILE), document).unwrap();

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let mut loaded = repo.load_by_account(player.account_id).unwrap().unwrap();
        assert_eq!(loaded.id, player.id);
        assert_eq!(loaded.account_id, player.account_id);
        assert_eq!(loaded.name, player.name);
        assert_eq!(loaded.gold, 500);
        assert_eq!(loaded.map_id, nro_domain::MapId(7));
        loaded.gems += 1;
        repo.save(&loaded, loaded.version).unwrap();

        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(
            reloaded
                .load_by_account(player.account_id)
                .unwrap()
                .unwrap()
                .gold,
            500
        );
        assert_eq!(
            opaque_fields_for(&root, player.account_id),
            vec![OpaquePlayerField {
                name: "shadow_asset".to_owned(),
                raw_value: shadow_raw.to_owned(),
            }]
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn account_protection_is_true_when_either_representation_is_true() {
        let root = test_data_dir("account-protection-true-wins");
        fs::create_dir_all(&root).unwrap();
        let canonical_false = test_player(AccountId(691), PlayerId(45), "LegacyProtected");
        let mut canonical_true = test_player(AccountId(692), PlayerId(46), "RustProtected");
        canonical_true.account_protection_enabled = true;
        write_accounts_for_players(&root, &[canonical_false.clone(), canonical_true.clone()]);
        write_player_documents(
            &root,
            &[
                player_document_with_raw_fields(
                    &canonical_false,
                    &[("baovetaikhoan", "[123,true,456]")],
                ),
                player_document_with_raw_fields(
                    &canonical_true,
                    &[("baovetaikhoan", "[123,false,456]")],
                ),
            ],
        );

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let mut loaded_false = repo
            .load_by_account(canonical_false.account_id)
            .unwrap()
            .unwrap();
        let loaded_true = repo
            .load_by_account(canonical_true.account_id)
            .unwrap()
            .unwrap();
        assert!(loaded_false.account_protection_enabled);
        assert!(loaded_true.account_protection_enabled);
        loaded_false.gold += 1;
        repo.save(&loaded_false, loaded_false.version).unwrap();

        assert_eq!(
            opaque_fields_for(&root, canonical_false.account_id)[0].raw_value,
            "[123,true,456]"
        );
        assert_eq!(
            opaque_fields_for(&root, canonical_true.account_id)[0].raw_value,
            "[123,false,456]"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn absolute_item_timers_and_holy_water_survive_save_and_restart() {
        let root = test_data_dir("absolute-item-timers");
        fs::create_dir_all(&root).unwrap();
        let mut player = test_player(AccountId(691), PlayerId(45), "TimedPlayer");
        let rebased_at_ms = 1_000_000;
        let mut values = [0_i64; 33];
        values[15] = 7_149;
        values[16] = 10;
        values[19] = 120_000;
        player.item_time =
            ItemTimeState::from_persisted(&values, rebased_at_ms, 7, 2_000_000).unwrap();
        write_accounts_for_players(&root, std::slice::from_ref(&player));
        write_player_fixture(&root, std::slice::from_ref(&player));

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let mut loaded = repo.load_by_account(player.account_id).unwrap().unwrap();
        assert_eq!(loaded.item_time.rebased_at_ms(), rebased_at_ms);
        assert_eq!(loaded.item_time.demon_tail_remaining_ms(1_060_000), 60_000);
        assert_eq!(loaded.item_time.legacy_values_at(1_060_000)[16], 9);
        assert_eq!(loaded.item_time.legacy_values_at(1_060_000)[15], 7_149);
        assert_eq!(loaded.item_time.holy_water_multiplier(1_999_999), 7);
        assert_eq!(loaded.item_time.holy_water_until_ms(), 2_000_000);
        loaded.gold += 1;
        repo.save(&loaded, loaded.version).unwrap();

        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let persisted = reloaded
            .load_by_account(player.account_id)
            .unwrap()
            .unwrap();
        assert_eq!(persisted.item_time, loaded.item_time);
        assert_eq!(
            persisted.item_time.demon_tail_remaining_ms(1_060_000),
            60_000
        );
        assert_eq!(persisted.item_time.holy_water_multiplier(1_999_999), 7);
        let document = fs::read_to_string(root.join(PLAYERS_FILE)).unwrap();
        assert!(document.contains(r#""rebased_at_ms":1000000"#));
        assert!(document.contains(r#""holy_water_multiplier":7"#));
        assert!(document.contains(r#""holy_water_until_ms":2000000"#));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn legacy_item_time_arrays_rebase_at_load_time() {
        let mut values = [0_i64; 33];
        values[19] = 120_000;
        let array = format!(
            "[{}]",
            values
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        );
        let legacy_rebase_ms = 50_000;
        for projection in [
            format!(r#""item_time":{array}"#),
            format!(r#""item_time":{{"legacy_values":{array}}}"#),
            format!(r#""data_item_time":{array}"#),
        ] {
            let document =
                format!(r#"{{"_id":45,"account_id":691,"name":"LegacyTimer",{projection}}}"#);
            let player = parse_player_line_at(&document, legacy_rebase_ms).unwrap();
            assert_eq!(player.item_time.rebased_at_ms(), legacy_rebase_ms);
            assert_eq!(
                player.item_time.demon_tail_remaining_ms(110_000),
                60_000,
                "projection should rebase once: {projection}"
            );
            assert_eq!(player.item_time.persisted_holy_water_multiplier(), 0);
            assert_eq!(player.item_time.holy_water_until_ms(), 0);

            let migrated = crate::encode_player_document(&player);
            let restarted = parse_player_line_at(&migrated, 100_000).unwrap();
            assert_eq!(restarted.item_time.rebased_at_ms(), legacy_rebase_ms);
            assert_eq!(
                restarted.item_time.demon_tail_remaining_ms(110_000),
                60_000,
                "canonical restart must not rebase again: {projection}"
            );
        }
    }

    #[test]
    fn malformed_item_time_projections_fail_closed() {
        let ten_values = "[0,0,0,0,0,0,0,0,0,0]";
        let malformed = [
            r#""item_time":{}"#.to_owned(),
            r#""item_time":[]"#.to_owned(),
            format!(r#""item_time":{{"legacy_values":{ten_values},"holy_water_multiplier":7}}"#),
            format!(
                r#""item_time":{{"legacy_values":{ten_values},"holy_water_multiplier":3,"holy_water_until_ms":1000}}"#
            ),
            format!(
                r#""item_time":{{"legacy_values":{ten_values},"rebased_at_ms":-1,"holy_water_multiplier":0,"holy_water_until_ms":0}}"#
            ),
            format!(
                r#""item_time":{{"legacy_values":{ten_values},"rebased_at_ms":1,"rebased_at_ms":2,"holy_water_multiplier":0,"holy_water_until_ms":0}}"#
            ),
            format!(r#""item_time":{{"legacy_values":{ten_values},"future_timer":123}}"#),
            r#""data_item_time":"[0,0,0,0,0,0,0,0,0,0]""#.to_owned(),
        ];
        for projection in malformed {
            let document =
                format!(r#"{{"_id":45,"account_id":691,"name":"BadTimer",{projection}}}"#);
            assert!(
                parse_player_line_at(&document, 50_000).is_none(),
                "projection should be rejected: {projection}"
            );
        }

        let root = test_data_dir("malformed-item-time");
        fs::create_dir_all(&root).unwrap();
        let player = test_player(AccountId(691), PlayerId(45), "BadTimer");
        write_accounts_for_players(&root, std::slice::from_ref(&player));
        fs::write(
            root.join(PLAYERS_FILE),
            format!(
                r#"{{"_id":45,"account_id":691,"name":"BadTimer","item_time":{{"legacy_values":{ten_values},"holy_water_multiplier":7}}}}"#
            ),
        )
        .unwrap();
        assert!(matches!(
            MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()),
            Err(PersistenceError::InvalidData(_))
        ));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn canonical_and_typed_legacy_aliases_are_not_retained_as_stale_extras() {
        let legacy_wallet = parse_player_line(
            r#"{"_id":45,"account_id":691,"name":"LegacyWallet","data_inventory":[11,22,33,44,55]}"#,
        )
        .unwrap();
        assert_eq!(
            (
                legacy_wallet.gold,
                legacy_wallet.gems,
                legacy_wallet.ruby,
                legacy_wallet.coupon,
                legacy_wallet.event_currency,
            ),
            (11, 22, 33, 44, 55)
        );

        let root = test_data_dir("owned-player-aliases");
        fs::create_dir_all(&root).unwrap();
        let mut player = test_player(AccountId(691), PlayerId(45), "OwnedAliases");
        player.gold = 321;
        write_accounts_for_players(&root, std::slice::from_ref(&player));
        let raw_fields = [
            ("gold", "999999"),
            ("data_inventory", "[1,2,3,4,5]"),
            ("data_item_time", "[0,0,0,0,0,0,0,0,0,0]"),
            ("have_tennis_space_ship", "1"),
            ("map_id", "999"),
            ("zone_id", "29"),
            ("x", "888"),
            ("y", "777"),
            ("skills_shortcut", "[9,9,9,9,9,9,9,9,9,9]"),
            ("phaobong", "777"),
            ("custom_opaque", r#"{"kept":true}"#),
        ];
        write_player_documents(
            &root,
            &[player_document_with_raw_fields(&player, &raw_fields)],
        );

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let mut live = repo.load_by_account(player.account_id).unwrap().unwrap();
        assert_eq!(
            live.gold, 321,
            "the first canonical field remains authoritative"
        );
        live.gems += 1;
        repo.save(&live, live.version).unwrap();

        let fields = parse_top_level_object_fields(
            fs::read_to_string(root.join(PLAYERS_FILE)).unwrap().trim(),
        )
        .unwrap();
        for owned_alias in [
            "data_inventory",
            "data_item_time",
            "have_tennis_space_ship",
            "map_id",
            "zone_id",
            "x",
            "y",
        ] {
            assert!(
                fields.iter().all(|field| field.name != owned_alias),
                "stale alias should be removed: {owned_alias}"
            );
        }
        assert_eq!(
            fields.iter().filter(|field| field.name == "gold").count(),
            1
        );
        assert_eq!(
            fields
                .iter()
                .find(|field| field.name == "custom_opaque")
                .map(|field| field.raw_value.as_str()),
            Some(r#"{"kept":true}"#)
        );
        assert_eq!(
            fields
                .iter()
                .find(|field| field.name == "skills_shortcut")
                .map(|field| field.raw_value.as_str()),
            Some("[9,9,9,9,9,9,9,9,9,9]")
        );
        assert_eq!(
            fields
                .iter()
                .find(|field| field.name == "phaobong")
                .map(|field| field.raw_value.as_str()),
            Some("777")
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn all_save_paths_reject_player_identity_changes() {
        let repo = MongoDbRepository::new(MongoDbConfig::default());
        let original = test_player(AccountId(691), PlayerId(45), "PlayerA");
        repo.insert_player(original.clone());

        let mut changed_id = original.clone();
        changed_id.id = PlayerId(46);
        assert!(matches!(
            repo.save(&changed_id, 0),
            Err(PersistenceError::InvalidData(_))
        ));

        let mut changed_name = original.clone();
        changed_name.name = "PlayerB".to_owned();
        assert!(matches!(
            repo.save_batch(&[(&changed_name, 0)]).as_slice(),
            [Err(PersistenceError::InvalidData(_))]
        ));

        let mut changed_account = original.clone();
        changed_account.account_id = AccountId(692);
        assert!(matches!(
            repo.save_player_and_consignment(&changed_account, 0, &[]),
            Err(PersistenceError::InvalidData(_))
        ));
        assert_eq!(
            repo.load_by_account(original.account_id).unwrap(),
            Some(original)
        );
    }

    #[test]
    fn load_by_account_refreshes_external_player_edits_without_restart() {
        let root = test_data_dir("hot-reload-player");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        let player = test_player(AccountId(691), PlayerId(45), "Tester");
        write_player_fixture(&root, std::slice::from_ref(&player));
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();

        let mut edited = player.clone();
        edited.gold = 77_777_777;
        edited.version = 99;
        write_players(&root, &[edited]);

        let loaded = repo.load_by_account(player.account_id).unwrap().unwrap();
        assert_eq!(loaded.gold, 77_777_777);
        assert_eq!(loaded.version, player.version);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn saving_another_player_preserves_external_edits() {
        let root = test_data_dir("merge-external-player");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        let player_a = test_player(AccountId(691), PlayerId(45), "PlayerA");
        let player_b = test_player(AccountId(692), PlayerId(46), "PlayerB");
        write_player_fixture(&root, &[player_a.clone(), player_b.clone()]);
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();

        let mut edited_a = player_a.clone();
        edited_a.gems = 8_888;
        write_players(&root, &[edited_a, player_b.clone()]);

        let mut live_b = repo.load_by_account(player_b.account_id).unwrap().unwrap();
        live_b.gold = 9_999;
        repo.save(&live_b, live_b.version).unwrap();

        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(
            reloaded
                .load_by_account(player_a.account_id)
                .unwrap()
                .unwrap()
                .gems,
            8_888
        );
        assert_eq!(
            reloaded
                .load_by_account(player_b.account_id)
                .unwrap()
                .unwrap()
                .gold,
            9_999
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn merge_keeps_protected_extras_and_refreshes_unprotected_extras() {
        let root = test_data_dir("merge-player-extras");
        fs::create_dir_all(&root).unwrap();
        let player_a = test_player(AccountId(691), PlayerId(45), "PlayerA");
        let player_b = test_player(AccountId(692), PlayerId(46), "PlayerB");
        write_accounts_for_players(&root, &[player_a.clone(), player_b.clone()]);
        write_player_documents(
            &root,
            &[
                player_document_with_raw_fields(&player_a, &[("asset_marker", r#""memory-a""#)]),
                player_document_with_raw_fields(&player_b, &[("asset_marker", r#""memory-b""#)]),
            ],
        );
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let mut live_a = repo.load_by_account(player_a.account_id).unwrap().unwrap();

        write_player_documents(
            &root,
            &[
                player_document_with_raw_fields(&player_a, &[("asset_marker", r#""disk-a""#)]),
                player_document_with_raw_fields(&player_b, &[("asset_marker", r#""disk-b""#)]),
            ],
        );
        live_a.gold += 1;
        repo.save(&live_a, live_a.version).unwrap();

        let stored = read_player_documents(&root.join(PLAYERS_FILE)).unwrap();
        let raw_marker = |account_id| {
            stored
                .iter()
                .find(|document| document.snapshot.account_id == account_id)
                .and_then(|document| {
                    document
                        .extras
                        .iter()
                        .find(|field| field.name == "asset_marker")
                })
                .map(|field| field.raw_value.as_str())
        };
        assert_eq!(raw_marker(player_a.account_id), Some(r#""memory-a""#));
        assert_eq!(raw_marker(player_b.account_id), Some(r#""disk-b""#));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejected_batch_request_does_not_overwrite_external_player_or_extras() {
        let root = test_data_dir("batch-rejected-extras");
        fs::create_dir_all(&root).unwrap();
        let player_a = test_player(AccountId(691), PlayerId(45), "PlayerA");
        let player_b = test_player(AccountId(692), PlayerId(46), "PlayerB");
        write_accounts_for_players(&root, &[player_a.clone(), player_b.clone()]);
        write_player_documents(
            &root,
            &[
                player_document_with_raw_fields(&player_a, &[("asset_marker", r#""memory-a""#)]),
                player_document_with_raw_fields(&player_b, &[("asset_marker", r#""memory-b""#)]),
            ],
        );
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let stale_a = repo.load_by_account(player_a.account_id).unwrap().unwrap();
        let mut live_b = repo.load_by_account(player_b.account_id).unwrap().unwrap();

        let mut edited_a = player_a.clone();
        edited_a.gold = 8_888;
        write_player_documents(
            &root,
            &[
                player_document_with_raw_fields(&edited_a, &[("asset_marker", r#""disk-a""#)]),
                player_document_with_raw_fields(&player_b, &[("asset_marker", r#""disk-b""#)]),
            ],
        );
        live_b.gold = 9_999;
        let results = repo.save_batch(&[(&stale_a, 99), (&live_b, live_b.version)]);
        assert!(matches!(results[0], Err(PersistenceError::Conflict { .. })));
        assert!(matches!(results[1], Ok(1)));

        let stored = read_player_documents(&root.join(PLAYERS_FILE)).unwrap();
        let stored_a = stored
            .iter()
            .find(|document| document.snapshot.account_id == player_a.account_id)
            .unwrap();
        assert_eq!(stored_a.snapshot.gold, 8_888);
        assert_eq!(
            stored_a
                .extras
                .iter()
                .find(|field| field.name == "asset_marker")
                .map(|field| field.raw_value.as_str()),
            Some(r#""disk-a""#)
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn saving_player_prefers_live_snapshot_over_external_edit() {
        let root = test_data_dir("live-player-wins");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        let player = test_player(AccountId(691), PlayerId(45), "Tester");
        write_player_fixture(&root, std::slice::from_ref(&player));
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let mut live = repo.load_by_account(player.account_id).unwrap().unwrap();

        let mut edited = player.clone();
        edited.gold = 111;
        edited.version = 99;
        write_players(&root, &[edited]);
        live.gold = 222;
        repo.save(&live, live.version).unwrap();

        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let persisted = reloaded
            .load_by_account(player.account_id)
            .unwrap()
            .unwrap();
        assert_eq!(persisted.gold, 222);
        assert_eq!(persisted.version, 1);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn consecutive_player_saves_do_not_reread_their_own_commits() {
        let root = test_data_dir("save-fingerprint-cache");
        fs::create_dir_all(&root).unwrap();
        let player = test_player(AccountId(691), PlayerId(45), "Tester");
        write_player_fixture(&root, std::slice::from_ref(&player));
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(repo.player_file_reads.load(Ordering::Relaxed), 1);

        let mut live = repo.load_by_account(player.account_id).unwrap().unwrap();
        live.gold = 111;
        live.version = repo.save(&live, live.version).unwrap();
        live.gold = 222;
        live.version = repo.save(&live, live.version).unwrap();
        live.gold = 333;
        let results = repo.save_batch(&[(&live, live.version)]);
        live.version = results.into_iter().next().unwrap().unwrap();
        live.gold = 444;
        repo.save_player_and_consignment(&live, live.version, &[])
            .unwrap();

        assert_eq!(
            repo.player_file_reads.load(Ordering::Relaxed),
            1,
            "successful local commits must refresh the cached players fingerprint"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn malformed_opaque_top_level_json_fails_closed() {
        let root = test_data_dir("malformed-opaque-json");
        fs::create_dir_all(&root).unwrap();
        let player = test_player(AccountId(691), PlayerId(45), "MalformedOpaque");
        write_accounts_for_players(&root, std::slice::from_ref(&player));
        let canonical = crate::encode_player_document(&player);
        let malformed = format!(
            "{},\"unknown_asset\":{{\"nested\":[1,]}}}}",
            canonical.strip_suffix('}').unwrap()
        );
        fs::write(root.join(PLAYERS_FILE), malformed).unwrap();

        let error = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap_err();
        assert!(matches!(error, PersistenceError::InvalidData(_)));
        assert!(error.to_string().contains("trailing comma"));

        write_player_documents(
            &root,
            &[player_document_with_raw_fields(
                &player,
                &[("baovetaikhoan", r#""not-an-array""#)],
            )],
        );
        let error = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap_err();
        assert!(matches!(error, PersistenceError::InvalidData(_)));
        assert!(error.to_string().contains("account protection"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn invalid_external_player_edit_does_not_mutate_cached_snapshot() {
        let root = test_data_dir("invalid-hot-reload");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        let player = test_player(AccountId(691), PlayerId(45), "Tester");
        write_player_fixture(&root, std::slice::from_ref(&player));
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        fs::write(root.join(PLAYERS_FILE), "{not valid player json}\n").unwrap();

        let error = repo.load_by_account(player.account_id).unwrap_err();
        assert!(matches!(error, PersistenceError::InvalidData(_)));
        assert_eq!(
            repo.players
                .read()
                .expect("players lock poisoned")
                .get(&player.account_id),
            Some(&player)
        );
        assert_eq!(
            fs::read_to_string(root.join(PLAYERS_FILE)).unwrap(),
            "{not valid player json}\n"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn full_player_document_round_trips_all_runtime_fields() {
        let mut player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(701),
                name: "RoundTrip".to_owned(),
                gender: Gender::Saiyan,
                head: 31,
            },
            PlayerId(55),
        );
        player.clan_id = Some(ClanId(9));
        player.has_tennis_spaceship = true;
        player.limit_power = 4;
        player.base_hp = 9_001;
        player.base_mp = 8_002;
        player.base_damage = 777;
        player.base_defense = 66;
        player.base_critical = 15;
        player.activity_points = 44;
        player.charms.wisdom_until_ms = 123_456;
        player.intrinsic = IntrinsicState {
            id: 24,
            param1: 15,
            param2: 2,
            count_open: 3,
            effect_active: true,
            skill_id: 25,
            cooldown_ms: 5_000,
            last_used_at_ms: 789,
            technique: TechniqueState::default(),
        };
        player.intrinsic.technique.core = TechniqueCore::Rage;
        player.intrinsic.technique.fragments[0].reroll_count = 7;
        player.intrinsic.technique.fragments[0].affixes[0] = FragmentAffix {
            stat: FragmentStat::AttackPercent,
            value: 13,
            quality: FragmentQuality::Orange,
            locked: true,
        };
        player.item_time = ItemTimeState::from_legacy(&[1; 33], 0).unwrap();
        player.item_time.martial_arts = nro_domain::MartialArtsProgress {
            day: 20_798,
            round: 2,
            chest_claimed: true,
            super_losses_today: 1,
        };
        player.item_time.noel = nro_domain::NoelProgress {
            day: 20444, balls: [0,1,20,34,39,49,50], candies: 997, hard_today: 5,
            hard_total: 21, free_wish:true, detector_until: 1797426000000, scores:[1,21000,41250],
            npc_gifts:15, boss_points:36, stars:5, costume_mask:127, chosen_costume:4, legacy_ice_ring:false, dup_points:9, buffs:[100,200,300,400], milestones: 3, claimed: 7, destruction: 2, blue_boxes: 3
        };
        player.item_time.daily_task = nro_domain::DailyTaskProgress {
            day: 20_798,
            claimed: 2,
            assignment: Some(nro_domain::DailyTaskAssignment {
                template_id: 3, difficulty: 1, mob_id: Some(nro_domain::MobTemplateId(4)),
                count: 10, target: 20,
            }),
        };
        player.mabu_egg = Some(MabuEggState {
            created_at_ms: 100,
            incubation_ms: 200,
        });
        player.selected_skill = Some(SkillTemplateId(4));
        player.event_points.lucky_money = 12;
        player.event_points.fireworks = 34;
        player.black_ball_rewards.expires_at_ms = [11, 22, 33, 44, 55, 66, 77];
        player.black_ball_rewards.last_claimed_at_ms = [1, 2, 3, 4, 5, 6, 7];
        player.black_ball_rewards.quantities = [7, 6, 5, 4, 3, 2, 1];
        player.used_gift_codes = vec!["WELCOME".to_owned(), "LIVE_2026".to_owned()];
        player.version = 7;

        let document = crate::encode_player_document(&player);
        assert_eq!(parse_player_line(&document), Some(player));
    }

    #[test]
    fn structured_collection_capacity_preserves_explicit_values_and_missing_defaults() {
        for default_capacity in [6, 13, 20] {
            for capacity in [0, 1, 2, 5, 12, 13, 19, 20, 99, 100, 150, 256] {
                let document = format!(
                    r#"{{"inventory":{{"capacity":{capacity},"items":[],"slot_created_at_ms":[]}}}}"#
                );
                let parsed =
                    parse_item_collection(&document, r#""inventory":"#, default_capacity).unwrap();
                assert_eq!(
                    parsed,
                    (Vec::new(), capacity, vec![0; capacity]),
                    "default={default_capacity} explicit={capacity}"
                );
            }
            let document = r#"{"inventory":{"items":[],"slot_created_at_ms":[]}}"#;
            let parsed =
                parse_item_collection(document, r#""inventory":"#, default_capacity).unwrap();
            assert_eq!(
                parsed,
                (Vec::new(), default_capacity, vec![0; default_capacity])
            );
        }
    }

    #[test]
    fn native_collection_normalization_preserves_valid_explicit_capacities() {
        for capacity in [0, 1, 2, 5, 12, 13, 19, 20, 99, 100, 150, 256] {
            let mut player = new_player_snapshot(
                &NewPlayer {
                    account_id: AccountId(705),
                    name: "ExplicitSlots".to_owned(),
                    gender: Gender::Earth,
                    head: 0,
                },
                PlayerId(59),
            );
            player.equipment.clear();
            player.inventory.clear();
            player.box_items.clear();
            player.equipment_capacity = capacity;
            player.equipment_slot_created_at_ms = vec![123; capacity];
            player.inventory_capacity = capacity;
            player.inventory_slot_created_at_ms = vec![234; capacity];
            player.box_capacity = capacity;
            player.box_slot_created_at_ms = vec![345; capacity];
            assert!(player.validate().is_ok(), "valid capacity={capacity}");
            let expected = player.clone();
            player.ensure_valid_capacities();
            assert_eq!(player, expected, "explicit capacity={capacity}");
        }
    }

    #[test]
    fn short_native_player_collections_round_trip_without_capacity_growth() {
        let mut player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(704),
                name: "ShortBag".to_owned(),
                gender: Gender::Earth,
                head: 0,
            },
            PlayerId(58),
        );
        player.has_tennis_spaceship = true;
        player.inventory_capacity = 5;
        player.inventory_slot_created_at_ms = vec![400, 200, 0, 123, 0];
        player.inventory = vec![nro_domain::ItemStack {
            slot: 0,
            template_id: nro_domain::ItemTemplateId(453),
            quantity: 1,
            options: vec![nro_domain::ItemOption {
                option_id: 73,
                param: 0,
            }],
            created_at_ms: 400,
        }];
        player.box_capacity = 3;
        player.box_slot_created_at_ms = vec![0, 456, 0];
        let document = crate::encode_player_document(&player);
        assert_eq!(parse_player_line(&document), Some(player));
    }

    #[test]
    fn legacy_giftcode_field_migrates_to_normalized_used_codes() {
        let player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(703),
                name: "LegacyGiftcode".to_owned(),
                gender: Gender::Earth,
                head: 0,
            },
            PlayerId(57),
        );
        let document = crate::encode_player_document(&player).replace(
            ",\"used_gift_codes\":[]",
            ",\"giftcode\":\"[\\\" old-code \\\",\\\"OLD-CODE\\\",\\\"bad code\\\"]\"",
        );
        let parsed = parse_player_line(&document).unwrap();
        assert_eq!(parsed.used_gift_codes, ["OLD-CODE"]);
    }

    #[test]
    fn player_skills_are_not_replaced_by_nested_pet_skills() {
        let mut player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(702),
                name: "NestedSkills".to_owned(),
                gender: Gender::Namek,
                head: 29,
            },
            PlayerId(56),
        );
        player
            .skills
            .iter_mut()
            .find(|skill| skill.template_id == SkillTemplateId(3))
            .unwrap()
            .point = 2;
        player.selected_skill = Some(SkillTemplateId(3));
        player.pet = Some(PetSnapshot {
            type_pet: 0,
            gender: 2,
            name: "Disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 0,
            limit_power: 0,
            power: 2_000,
            potential: 2_000,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 0,
            base_critical: 0,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 100,
            mp: 100,
            equipment: Vec::new(),
            equipment_capacity: 13,
            equipment_slot_created_at_ms: vec![0; 13],
            skills: vec![nro_domain::LearnedSkill {
                template_id: SkillTemplateId(4),
                point: 1,
                last_used_at_ms: 0,
                current_level: 0,
            }],
        });

        let document = crate::encode_player_document(&player);
        let parsed = parse_player_line(&document).unwrap();

        assert_eq!(parsed.skills, player.skills);
        assert_eq!(
            parsed.pet.as_ref().unwrap().skills,
            player.pet.unwrap().skills
        );
    }

    #[test]
    fn malformed_player_numbers_are_rejected_instead_of_wrapping() {
        let invalid_documents = [
            r#"{"_id":1,"account_id":1,"name":"negative-time","mabu_egg":{"created_at_ms":-1,"incubation_ms":1}}"#,
            r#"{"_id":1,"account_id":1,"name":"large-charm","charms":{"wisdom_until_ms":9223372036854775808}}"#,
            r#"{"_id":1,"account_id":1,"name":"small-charm","charms":{"wisdom_until_ms":-9223372036854775809}}"#,
            r#"{"_id":1,"account_id":1,"name":"large-head","head":32768}"#,
            r#"{"_id":1,"account_id":1,"name":"large-map","location":{"map_id":32768}}"#,
            r#"{"_id":1,"account_id":1,"name":"large-slot","inventory":{"items":[{"slot":65536,"template_id":1,"quantity":1,"created_at_ms":0}]}}"#,
            r#"{"_id":1,"account_id":1,"name":"large-skill-point","skills":[{"template_id":1,"point":256,"last_used_at_ms":0,"current_level":0}]}"#,
            r#"{"_id":1,"account_id":1,"name":"large-intrinsic","intrinsic":{"param1":32768}}"#,
            r#"{"_id":1,"account_id":1,"name":"short-technique","intrinsic":{"technique":[1,2,3]}}"#,
            r#"{"_id":1,"account_id":1,"name":"bad-technique-core","intrinsic":{"technique":[99,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}}"#,
            r#"{"_id":1,"account_id":1,"name":"nested-friend","friends":[[2,"Bad",1,2,3,4,5]]}"#,
            r#"{"_id":1,"account_id":1,"name":"large-enemy-bag","enemies":["[2,\"Bad\",1,2,3,128,5]"]}"#,
        ];

        for document in invalid_documents {
            assert!(
                parse_player_line(document).is_none(),
                "accepted malformed player document: {document}"
            );
        }
    }

    #[test]
    fn charm_native_documents_preserve_all_original_4800_signed_deadline_steps() {
        let mut player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(1_898),
                name: "charmcodec98".to_owned(),
                gender: Gender::Earth,
                head: 0,
            },
            PlayerId(898),
        );
        let mut checked = 0;
        for row in include_str!("../../../nro-server/testdata/charm_shop_deadlines_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let values = fields[24]
                .split(';')
                .map(|value| value.parse::<i64>().unwrap())
                .collect::<Vec<_>>();
            player.charms = CharmState {
                wisdom_until_ms: values[0],
                strength_until_ms: values[1],
                armor_until_ms: values[2],
                heroic_until_ms: values[3],
                immortality_until_ms: values[4],
                endurance_until_ms: values[5],
                attraction_until_ms: values[6],
                disciple_until_ms: values[7],
                wisdom_x3_until_ms: values[8],
                wisdom_x4_until_ms: values[9],
                aura_until_ms: 0,
            };
            let document = crate::encode_player_document(&player);
            assert_eq!(
                parse_player_line(&document),
                Some(player.clone()),
                "case={}/{}",
                fields[0],
                fields[1]
            );
            checked += 1;
        }
        assert_eq!(checked, 4800);
    }

    #[test]
    fn consignment_document_round_trips() {
        let record = ConsignmentRecord {
            id: 8,
            player_id: PlayerId(45),
            tab: 2,
            item_id: nro_domain::ItemTemplateId(194),
            gold_price: 12_000,
            ruby_price: 5,
            quantity: 9_999,
            options: vec![nro_domain::ItemOption {
                option_id: 30,
                param: 1,
            }],
            listed_at_ms: 123_456,
            sold: false,
        };
        let encoded = encode_consignment_record(&record);
        assert_eq!(parse_consignment_line(&encoded), Some(record));
    }

    #[test]
    fn document_item_decoders_cap_equipment_stars_at_eight() {
        let items = parse_items_json(
            r#"{"items":[{"slot":0,"template_id":1,"quantity":1,"options":[{"id":107,"param":12},{"id":102,"param":15}],"created_at_ms":0}]}"#,
        )
        .unwrap();
        assert_eq!(items[0].options[0].param, nro_domain::MAX_EQUIPMENT_STARS);
        assert_eq!(items[0].options[1].param, nro_domain::MAX_EQUIPMENT_STARS);

        let listing = parse_consignment_line(
            r#"{"_id":1,"player_id":2,"tab":0,"item_id":1,"gold_price":1,"ruby_price":-1,"quantity":1,"options":[{"id":107,"param":99}],"listed_at_ms":0,"sold":false}"#,
        )
        .unwrap();
        assert_eq!(listing.options[0].param, nro_domain::MAX_EQUIPMENT_STARS);
    }

    #[test]
    fn parse_items_json_handles_arbitrary_key_ordering_and_spacing() {
        let items = parse_items_json(
            r#"{"items":[{"template_id": 457, "quantity": 10, "slot": 3, "created_at_ms": 1234, "options": []}]}"#,
        )
        .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].slot, 3);
        assert_eq!(items[0].template_id.0, 457);
        assert_eq!(items[0].quantity, 10);
        assert_eq!(items[0].created_at_ms, 1234);
    }

    #[test]
    fn malformed_clan_document_fails_repository_load() {
        let root = test_data_dir("invalid-clan");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        fs::write(root.join("players.json"), "").unwrap();
        fs::write(root.join(CLANS_FILE), "{not valid clan json}\n").unwrap();

        let error = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap_err();
        assert!(error.to_string().contains("clan.json document 1"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn malformed_clan_member_fails_repository_load() {
        let root = test_data_dir("invalid-clan-member");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        fs::write(root.join(PLAYERS_FILE), "").unwrap();
        fs::write(
            root.join(CLANS_FILE),
            r#"{"_id":7,"NAME":"Broken","members":["{\"id\":45}"]}"#,
        )
        .unwrap();

        let error = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap_err();
        assert!(error.to_string().contains("clan.json document 1"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_player_save_restores_snapshot_and_version() {
        let root = test_data_dir("player-save-rollback");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        let player = test_player(AccountId(691), PlayerId(45), "Tester");
        write_player_fixture(&root, std::slice::from_ref(&player));
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        fs::create_dir(root.join(format!("{PLAYERS_FILE}.tmp"))).unwrap();

        let mut replacement = player.clone();
        replacement.gold = 999;
        assert!(repo.save(&replacement, 0).is_err());
        assert_eq!(
            repo.load_by_account(AccountId(691)).unwrap(),
            Some(player.clone())
        );

        fs::remove_dir(root.join(format!("{PLAYERS_FILE}.tmp"))).unwrap();
        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(
            reloaded.load_by_account(AccountId(691)).unwrap(),
            Some(player)
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn player_and_consignment_commit_together() {
        use crate::ConsignmentRepository;

        let root = test_data_dir("player-market-commit");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        let player = test_player(AccountId(691), PlayerId(45), "Tester");
        write_player_fixture(&root, std::slice::from_ref(&player));
        fs::write(root.join(CONSIGNMENT_FILE), "").unwrap();
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();

        let mut replacement = player.clone();
        replacement.gold = 777;
        let listing = test_consignment_record(1, 321);
        let version = repo
            .save_player_and_consignment(&replacement, 0, std::slice::from_ref(&listing))
            .unwrap();
        assert_eq!(version, 1);
        assert!(!root.join(TRANSACTION_MARKER).exists());
        assert!(!root.join(format!("{PLAYERS_FILE}.bak")).exists());
        assert!(!root.join(format!("{CONSIGNMENT_FILE}.bak")).exists());

        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let mut expected = replacement;
        expected.version = 1;
        assert_eq!(
            reloaded.load_by_account(AccountId(691)).unwrap(),
            Some(expected)
        );
        assert_eq!(reloaded.load_consignment().unwrap(), vec![listing]);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_consignment_save_restores_memory_state() {
        use crate::ConsignmentRepository;

        let root = test_data_dir("consignment-rollback");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        fs::write(root.join("players.json"), "").unwrap();
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let original = test_consignment_record(1, 100);
        repo.save_consignment(std::slice::from_ref(&original))
            .unwrap();
        fs::create_dir(root.join(format!("{CONSIGNMENT_FILE}.tmp"))).unwrap();

        let replacement = test_consignment_record(2, 200);
        assert!(
            repo.save_consignment(std::slice::from_ref(&replacement))
                .is_err()
        );
        assert_eq!(repo.load_consignment().unwrap(), vec![original.clone()]);

        fs::remove_dir(root.join(format!("{CONSIGNMENT_FILE}.tmp"))).unwrap();
        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(reloaded.load_consignment().unwrap(), vec![original]);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_clan_save_restores_memory_state() {
        use crate::ClanRepository;

        let root = test_data_dir("clan-rollback");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        fs::write(root.join("players.json"), "").unwrap();
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let original = test_clan(7, "Capsule Corp");
        repo.save_clan(&original).unwrap();
        fs::create_dir(root.join(format!("{CLANS_FILE}.tmp"))).unwrap();

        let replacement = test_clan(7, "Red Ribbon");
        assert!(repo.save_clan(&replacement).is_err());
        assert_eq!(repo.load_clans().unwrap(), vec![original.clone()]);

        fs::remove_dir(root.join(format!("{CLANS_FILE}.tmp"))).unwrap();
        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(reloaded.load_clans().unwrap(), vec![original]);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn prepared_transaction_is_rolled_back_on_reload() {
        let root = test_data_dir("prepared-recovery");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        fs::write(root.join(PLAYERS_FILE), "old players\n").unwrap();
        fs::write(root.join(CONSIGNMENT_FILE), "old market\n").unwrap();
        fs::rename(
            root.join(PLAYERS_FILE),
            root.join(format!("{PLAYERS_FILE}.bak")),
        )
        .unwrap();
        fs::rename(
            root.join(CONSIGNMENT_FILE),
            root.join(format!("{CONSIGNMENT_FILE}.bak")),
        )
        .unwrap();
        fs::write(root.join(PLAYERS_FILE), "new players\n").unwrap();
        fs::write(root.join(CONSIGNMENT_FILE), "new market\n").unwrap();
        fs::write(
            root.join(TRANSACTION_MARKER),
            "0\ntransaction=players+consignment\nexisting=players.json,consignment_market.json\n",
        )
        .unwrap();

        recover_incomplete_transaction(&root).unwrap();
        assert_eq!(
            fs::read_to_string(root.join(PLAYERS_FILE)).unwrap(),
            "old players\n"
        );
        assert_eq!(
            fs::read_to_string(root.join(CONSIGNMENT_FILE)).unwrap(),
            "old market\n"
        );
        assert!(!root.join(TRANSACTION_MARKER).exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn prepared_transaction_recovers_when_players_destination_is_missing() {
        let root = test_data_dir("prepared-missing-player-recovery");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        fs::write(root.join(format!("{PLAYERS_FILE}.bak")), "").unwrap();
        fs::write(
            root.join(TRANSACTION_MARKER),
            "0\ntransaction=players\nexisting=players.json\n",
        )
        .unwrap();

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert!(repo.load_by_account(AccountId(691)).unwrap().is_none());
        assert!(root.join(PLAYERS_FILE).is_file());
        assert!(!root.join(format!("{PLAYERS_FILE}.bak")).exists());
        assert!(!root.join(TRANSACTION_MARKER).exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn committed_transaction_keeps_new_files_on_reload() {
        let root = test_data_dir("committed-recovery");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        fs::write(root.join(PLAYERS_FILE), "new players\n").unwrap();
        fs::write(root.join(CONSIGNMENT_FILE), "new market\n").unwrap();
        fs::write(root.join(format!("{PLAYERS_FILE}.bak")), "old players\n").unwrap();
        fs::write(root.join(format!("{CONSIGNMENT_FILE}.bak")), "old market\n").unwrap();
        fs::write(
            root.join(TRANSACTION_MARKER),
            "1\ntransaction=players+consignment\nexisting=players.json,consignment_market.json\n",
        )
        .unwrap();

        recover_incomplete_transaction(&root).unwrap();
        assert_eq!(
            fs::read_to_string(root.join(PLAYERS_FILE)).unwrap(),
            "new players\n"
        );
        assert_eq!(
            fs::read_to_string(root.join(CONSIGNMENT_FILE)).unwrap(),
            "new market\n"
        );
        assert!(!root.join(format!("{PLAYERS_FILE}.bak")).exists());
        assert!(!root.join(format!("{CONSIGNMENT_FILE}.bak")).exists());
        assert!(!root.join(TRANSACTION_MARKER).exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn marker_commit_only_changes_the_phase_byte() {
        let root = test_data_dir("marker-commit");
        fs::create_dir_all(&root).unwrap();
        let marker = root.join(TRANSACTION_MARKER);
        let transaction = TransactionMarker {
            transaction: PersistenceTransaction::PlayersAndConsignment,
            phase: TransactionPhase::Prepared,
            existing_files: vec![PLAYERS_FILE.to_owned(), CONSIGNMENT_FILE.to_owned()],
        };
        write_transaction_marker(&marker, &transaction).unwrap();
        let before = fs::read(&marker).unwrap();

        mark_transaction_committed(&marker).unwrap();
        let after = fs::read(&marker).unwrap();
        assert_eq!(after[0], b'1');
        assert_eq!(&after[1..], &before[1..]);
        assert_eq!(
            parse_transaction_marker(&marker, std::str::from_utf8(&after).unwrap())
                .unwrap()
                .phase,
            TransactionPhase::Committed
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn clan_save_survives_reload() {
        use crate::ClanRepository;

        let root = test_data_dir("clan-save-reload");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        fs::write(root.join("players.json"), "").unwrap();

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let clan = test_clan(7, "Capsule Corp");
        repo.save_clan(&clan).unwrap();

        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(reloaded.load_clans().unwrap(), vec![clan]);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn clan_zero_id_is_preserved_and_only_negative_ids_are_allocated() {
        use crate::ClanRepository;

        let root = test_data_dir("clan-zero-id");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        fs::write(root.join("players.json"), "").unwrap();

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert_eq!(
            repo.save_clan(&test_clan(0, "Legacy Zero")).unwrap(),
            ClanId(0)
        );
        assert_eq!(
            repo.save_clan(&test_clan(-1, "New Clan")).unwrap(),
            ClanId(1)
        );
        assert!(matches!(
            repo.save_clan(&test_clan(-2, "Invalid Clan")),
            Err(PersistenceError::InvalidData(_))
        ));
        assert!(matches!(
            repo.delete_clan(ClanId(-1)),
            Err(PersistenceError::InvalidData(_))
        ));

        let mut ids = repo
            .load_clans()
            .unwrap()
            .into_iter()
            .map(|clan| clan.id)
            .collect::<Vec<_>>();
        ids.sort_unstable_by_key(|id| id.0);
        assert_eq!(ids, vec![ClanId(0), ClanId(1)]);

        fs::remove_dir_all(root).unwrap();
    }

    fn test_clan(id: i64, name: &str) -> crate::ClanRecord {
        crate::ClanRecord {
            id: ClanId(id),
            name: name.to_owned(),
            name2: "CC".to_owned(),
            slogan: "Build the future".to_owned(),
            img_id: 12,
            power_point: 9_876_543,
            max_member: 15,
            clan_point: 321,
            level: 4,
            members: vec![crate::ClanMemberRecord {
                id: PlayerId(45),
                name: "Bulma \"Brief\"".to_owned(),
                head: 101,
                body: 102,
                leg: 103,
                role: 0,
                power: 4_567_890,
                donate: 17,
                receive_donate: 8,
                clan_point: 44,
                member_point: 55,
                join_time: 1_700_000_000,
                ask_pea_time: 1_700_000_123_456,
            }],
            create_time: 1_699_999_999,
        }
    }

    fn test_consignment_record(id: i32, gold_price: i64) -> ConsignmentRecord {
        ConsignmentRecord {
            id,
            player_id: PlayerId(45),
            tab: 2,
            item_id: nro_domain::ItemTemplateId(194),
            gold_price,
            ruby_price: 5,
            quantity: 3,
            options: Vec::new(),
            listed_at_ms: 123_456,
            sold: false,
        }
    }

    fn test_player(account_id: AccountId, player_id: PlayerId, name: &str) -> PlayerSnapshot {
        new_player_snapshot(
            &NewPlayer {
                account_id,
                name: name.to_owned(),
                gender: Gender::Earth,
                head: 0,
            },
            player_id,
        )
    }

    #[test]
    fn newly_created_players_start_without_opaque_fields() {
        let root = test_data_dir("new-player-extras");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("accounts.json"),
            r#"{"_id":691,"username":"tester","password":"secret","ban":0}"#,
        )
        .unwrap();
        fs::write(root.join(PLAYERS_FILE), "").unwrap();
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let new_player = NewPlayer {
            account_id: AccountId(691),
            name: "FreshPl".to_owned(),
            gender: Gender::Earth,
            head: 0,
        };

        repo.create(&new_player).unwrap();

        assert!(
            repo.player_extras
                .read()
                .expect("player extras lock poisoned")
                .get(&new_player.account_id)
                .is_some_and(Vec::is_empty)
        );
        assert!(opaque_fields_for(&root, new_player.account_id).is_empty());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_rejects_a_duplicate_player_name() {
        let root = test_data_dir("duplicate-player-name");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        let existing = test_player(AccountId(691), PlayerId(45), "PlayerA");
        write_player_fixture(&root, std::slice::from_ref(&existing));
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();

        let duplicate = NewPlayer {
            account_id: AccountId(692),
            name: existing.name.to_ascii_lowercase(),
            gender: Gender::Saiyan,
            head: 6,
        };
        assert!(matches!(
            repo.create(&duplicate),
            Err(PersistenceError::DuplicateName)
        ));
        assert!(
            repo.load_by_account(duplicate.account_id)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            read_player_snapshots(&root.join(PLAYERS_FILE))
                .unwrap()
                .len(),
            1
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_rejects_a_duplicate_vietnamese_player_name() {
        let root = test_data_dir("duplicate-vietnamese-player-name");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("accounts.json"), "").unwrap();
        let existing = test_player(AccountId(691), PlayerId(45), "TrầnAnh");
        write_player_fixture(&root, std::slice::from_ref(&existing));
        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();

        let duplicate = NewPlayer {
            account_id: AccountId(692),
            name: "trầnanh".to_owned(),
            gender: Gender::Saiyan,
            head: 6,
        };
        assert!(matches!(
            repo.create(&duplicate),
            Err(PersistenceError::DuplicateName)
        ));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unknown_account_is_rejected_instead_of_created_in_memory() {
        let repo = MongoDbRepository::new(MongoDbConfig::default());
        assert_eq!(repo.authenticate("ghost", "secret").unwrap(), None);
        assert!(repo.find_by_username("ghost").unwrap().is_none());
    }

    #[test]
    fn missing_nosql_files_fail_instead_of_starting_empty() {
        let root = test_data_dir("missing-files");
        fs::create_dir_all(&root).unwrap();
        let error = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap_err();
        assert!(error.to_string().contains("NoSQL files were not found"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn benchmark_persist_players_baseline_cost() {
        let root = test_data_dir("bench-baseline");
        fs::create_dir_all(&root).unwrap();
        let mut accounts_json = String::new();
        let mut players_json = String::new();
        for i in 1..=500 {
            accounts_json.push_str(&format!(
                r#"{{"_id":{},"username":"user{}","password":"hash","ban":0}}"#,
                i, i
            ));
            accounts_json.push('\n');
            let p = test_player(AccountId(i), PlayerId(i), &format!("Player{}", i));
            players_json.push_str(&crate::encode_player_document(&p));
            players_json.push('\n');
        }
        fs::write(root.join("accounts.json"), accounts_json).unwrap();
        fs::write(root.join(PLAYERS_FILE), players_json).unwrap();

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let mut target_player = repo.load_by_account(AccountId(1)).unwrap().unwrap();

        let start = std::time::Instant::now();
        let iterations = 20;
        for version in 0..iterations {
            target_player.gold += 100;
            let next_v = repo.save(&target_player, version).unwrap();
            target_player.version = next_v;
        }
        let elapsed = start.elapsed();
        eprintln!(
            "BASELINE_MEASUREMENT: {} saves on 500 players took {:?} ({:?}/save)",
            iterations,
            elapsed,
            elapsed / iterations as u32
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn test_persist_players_change_journal_performance_and_compatibility() {
        let root = test_data_dir("bench-journal");
        fs::create_dir_all(&root).unwrap();
        let mut accounts_json = String::new();
        let mut players_json = String::new();
        for i in 1..=500 {
            accounts_json.push_str(&format!(
                r#"{{"_id":{},"username":"user{}","password":"hash","ban":0}}"#,
                i, i
            ));
            accounts_json.push('\n');
            let p = test_player(AccountId(i), PlayerId(i), &format!("Player{}", i));
            players_json.push_str(&crate::encode_player_document(&p));
            players_json.push('\n');
        }
        fs::write(root.join("accounts.json"), accounts_json).unwrap();
        fs::write(root.join(PLAYERS_FILE), players_json).unwrap();

        let config = MongoDbConfig {
            use_change_journal: true,
            ..MongoDbConfig::default()
        };
        let repo = MongoDbRepository::from_data_dir(&root, config.clone()).unwrap();
        let mut target_player = repo.load_by_account(AccountId(1)).unwrap().unwrap();

        let start = std::time::Instant::now();
        let iterations = 50;
        for version in 0..iterations {
            target_player.gold += 1_000;
            let next_v = repo.save(&target_player, version).unwrap();
            target_player.version = next_v;
        }
        let elapsed = start.elapsed();
        eprintln!(
            "CHANGE_JOURNAL_MEASUREMENT: {} saves on 500 players took {:?} ({:?}/save)",
            iterations,
            elapsed,
            elapsed / iterations as u32
        );

        // 1. Verify reload with journal present recovers exact latest state
        let reloaded = MongoDbRepository::from_data_dir(&root, config.clone()).unwrap();
        let loaded_player = reloaded.load_by_account(AccountId(1)).unwrap().unwrap();
        assert_eq!(loaded_player.gold, target_player.gold);
        assert_eq!(loaded_player.version, iterations);

        // 2. Compact players: merges journal into players.json and truncates journal
        repo.compact_players().unwrap();
        assert!(
            !root.join("players.journal").exists(),
            "compact_players must remove journal"
        );
        // 3. Verify legacy reload from compacted players.json without journal works seamlessly
        let legacy_config = MongoDbConfig::default(); // use_change_journal = false
        let legacy_reloaded = MongoDbRepository::from_data_dir(&root, legacy_config).unwrap();
        let legacy_player = legacy_reloaded
            .load_by_account(AccountId(1))
            .unwrap()
            .unwrap();
        assert_eq!(legacy_player.gold, target_player.gold);
        assert_eq!(legacy_player.version, iterations);

        // 4. Test backup and restore tool
        let backup_dir = root.join("backup_test");
        repo.create_backup(&backup_dir).unwrap();
        assert!(backup_dir.join(PLAYERS_FILE).is_file());
        assert!(backup_dir.join("accounts.json").is_file());

        // Mutate live and restore from backup
        target_player.gold = 999;
        repo.save(&target_player, target_player.version).unwrap();
        assert_eq!(
            repo.load_by_account(AccountId(1)).unwrap().unwrap().gold,
            999
        );

        repo.restore_backup(&backup_dir).unwrap();
        let restored_player = repo.load_by_account(AccountId(1)).unwrap().unwrap();
        assert_eq!(
            restored_player.gold, 2_050_000,
            "restore_backup restores exact snapshot"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn test_journal_atomic_transaction_crash_safety_and_rollback() {
        use std::io::Write;
        let root = test_data_dir("journal-atomic-tx");
        fs::create_dir_all(&root).unwrap();
        let accounts_json = concat!(
            "{\"_id\":1,\"username\":\"user1\",\"password\":\"test\",\"ban\":0,\"active\":1}\n",
            "{\"_id\":2,\"username\":\"user2\",\"password\":\"test\",\"ban\":0,\"active\":1}\n"
        );
        let players_json = concat!(
            "{\"_id\":10,\"account_id\":1,\"name\":\"Hero1\",\"gender\":0,\"head\":0,\"power\":100,\"gold\":50000}\n",
            "{\"_id\":20,\"account_id\":2,\"name\":\"Hero2\",\"gender\":0,\"head\":0,\"power\":100,\"gold\":50000}\n"
        );
        fs::write(root.join("accounts.json"), accounts_json).unwrap();
        fs::write(root.join(PLAYERS_FILE), players_json).unwrap();

        let config = MongoDbConfig {
            use_change_journal: true,
            ..MongoDbConfig::default()
        };

        let repo = MongoDbRepository::from_data_dir(&root, config.clone()).unwrap();
        let mut p1 = repo.load_by_account(AccountId(1)).unwrap().unwrap();
        let mut p2 = repo.load_by_account(AccountId(2)).unwrap().unwrap();
        assert_eq!(p1.gold, 50_000);
        assert_eq!(p2.gold, 50_000);

        p1.gold = 30_000;
        p2.gold = 70_000;
        let versions = repo.save_batch_atomic(&[(&p1, 0), (&p2, 0)]).unwrap();
        assert_eq!(versions.len(), 2);
        p1.version = versions[0];
        p2.version = versions[1];

        let reloaded = MongoDbRepository::from_data_dir(&root, config.clone()).unwrap();
        let r1 = reloaded.load_by_account(AccountId(1)).unwrap().unwrap();
        let r2 = reloaded.load_by_account(AccountId(2)).unwrap().unwrap();
        assert_eq!(r1.gold, 30_000);
        assert_eq!(r2.gold, 70_000);

        let journal_path = root.join("players.journal");
        let mut file = OpenOptions::new().append(true).open(&journal_path).unwrap();
        writeln!(
            file,
            "{{\"__tx\":\"begin\",\"tx_id\":\"crash_tx_999\",\"count\":2}}"
        )
        .unwrap();
        p1.gold = 1;
        let p1_line =
            crate::mongodb_repo::encode_stored_player(&p1, &std::collections::HashMap::new());
        writeln!(file, "{p1_line}").unwrap();
        file.flush().unwrap();
        file.sync_all().unwrap();
        drop(file);

        let crash_reloaded = MongoDbRepository::from_data_dir(&root, config.clone()).unwrap();
        let c1 = crash_reloaded
            .load_by_account(AccountId(1))
            .unwrap()
            .unwrap();
        let c2 = crash_reloaded
            .load_by_account(AccountId(2))
            .unwrap()
            .unwrap();
        assert_eq!(
            c1.gold, 30_000,
            "uncommitted partial transaction must not mutate player 1"
        );
        assert_eq!(c2.gold, 70_000, "player 2 remains unchanged");

        let mut valid_p1 = c1.clone();
        let mut valid_p2 = c2.clone();
        valid_p1.gold = 25_000;
        valid_p2.gold = 75_000;
        let v2 = crash_reloaded
            .save_batch_atomic(&[(&valid_p1, valid_p1.version), (&valid_p2, valid_p2.version)])
            .unwrap();
        assert_eq!(v2.len(), 2);

        let final_reloaded = MongoDbRepository::from_data_dir(&root, config).unwrap();
        assert_eq!(
            final_reloaded
                .load_by_account(AccountId(1))
                .unwrap()
                .unwrap()
                .gold,
            25_000
        );
        assert_eq!(
            final_reloaded
                .load_by_account(AccountId(2))
                .unwrap()
                .unwrap()
                .gold,
            75_000
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn leaving_existing_clan_must_remain_left_after_repository_reload() {
        use crate::{ClanMemberRecord, ClanRecord, ClanRepository};
        let root = test_data_dir("clan-leave");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("accounts.json"),
            concat!(
                "{\"_id\":1,\"username\":\"auditmember\",\"password\":\"test-only\",\"ban\":0}\n",
                "{\"_id\":2,\"username\":\"auditleader\",\"password\":\"test-only\",\"ban\":0}\n"
            ),
        )
        .unwrap();
        fs::write(root.join(PLAYERS_FILE), "").unwrap();
        let repository = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        for (account_id, name) in [(1, "audmember"), (2, "audleader")] {
            repository
                .create(&NewPlayer {
                    account_id: AccountId(account_id),
                    name: name.to_owned(),
                    gender: Gender::Earth,
                    head: 0,
                })
                .unwrap();
        }
        let mut member = repository.load_by_account(AccountId(1)).unwrap().unwrap();
        let leader = repository.load_by_account(AccountId(2)).unwrap().unwrap();

        let clan_member = |player: &PlayerSnapshot, role: u8| ClanMemberRecord {
            id: player.id,
            name: player.name.clone(),
            head: 0,
            body: 0,
            leg: 0,
            role,
            power: player.power,
            donate: 0,
            receive_donate: 0,
            clan_point: 0,
            member_point: 0,
            join_time: 1,
            ask_pea_time: 0,
        };

        let mut clan = ClanRecord {
            id: ClanId(7),
            name: "AuditClan".to_owned(),
            name2: "AC".to_owned(),
            slogan: "Synthetic audit fixture".to_owned(),
            img_id: 0,
            power_point: member.power + leader.power,
            max_member: 15,
            clan_point: 0,
            level: 1,
            members: vec![clan_member(&leader, 0), clan_member(&member, 2)],
            create_time: 1,
        };
        member.clan_id = Some(clan.id);
        member.version = repository
            .save_player_and_clan(&member, member.version, &clan)
            .unwrap()
            .0;
        clan.members.retain(|entry| entry.id != member.id);
        clan.power_point = leader.power;
        member.clan_id = None;
        repository
            .save_player_and_clan(&member, member.version, &clan)
            .unwrap();
        drop(repository);

        let reloaded = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let persisted = reloaded
            .load_by_account(member.account_id)
            .unwrap()
            .unwrap();
        let saved_clans = reloaded.load_clans().unwrap();
        assert!(
            !saved_clans[0]
                .members
                .iter()
                .any(|entry| entry.id == member.id)
        );
        assert_eq!(
            persisted.clan_id, None,
            "departed member retains the old clan in storage"
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn test_secondary_indices_o1_lookup_by_id_and_name() {
        let root = test_data_dir("secondary-indices");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join(ACCOUNTS_FILE),
            r#"{"_id":1,"username":"gohan","password":"p"}"#,
        )
        .unwrap();
        fs::write(root.join(PLAYERS_FILE), "").unwrap();

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        let p_id = repo
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "GohanSon".to_owned(),
                gender: Gender::Earth,
                head: 1,
            })
            .unwrap();

        // Lookup by ID (O(1))
        let by_id = repo.load_by_id(p_id).unwrap().expect("player exists by ID");
        assert_eq!(by_id.id, p_id);
        assert_eq!(by_id.name, "GohanSon");

        // Lookup by Name (O(1), case-insensitive)
        let by_name = repo
            .load_by_name("gohanson")
            .unwrap()
            .expect("player exists by lowercase name");
        assert_eq!(by_name.id, p_id);

        let by_name_exact = repo
            .load_by_name("GohanSon")
            .unwrap()
            .expect("player exists by exact name");
        assert_eq!(by_name_exact.id, p_id);

        // Non-existent lookups
        assert!(repo.load_by_id(PlayerId(999_999)).unwrap().is_none());
        assert!(repo.load_by_name("nobody").unwrap().is_none());

        // Duplicate creation rejected in O(1)
        assert!(matches!(
            repo.create(&NewPlayer {
                account_id: AccountId(2),
                name: "GOHANSON".to_owned(),
                gender: Gender::Earth,
                head: 2,
            }),
            Err(PersistenceError::DuplicateName)
        ));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn update_account_login_metadata_updates_fingerprint_and_avoids_refresh() {
        let root = test_data_dir("login-metadata-fingerprint");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join(ACCOUNTS_FILE),
            r#"{"_id":1,"username":"cuong","password":"p","server_login":-1}"#,
        )
        .unwrap();
        fs::write(root.join(PLAYERS_FILE), "").unwrap();

        let repo = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        assert!(!repo.accounts_file_needs_refresh().unwrap());

        repo.update_account_login_metadata(
            AccountId(1),
            1,
            Some("127.0.0.1"),
            Some("1788600000000"),
        )
        .unwrap();

        assert!(!repo.accounts_file_needs_refresh().unwrap());

        let account = repo.find_by_username("cuong").unwrap().unwrap();
        assert_eq!(account.id, AccountId(1));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn parse_documents_support_both_id_and_underscore_id() {
        let acc_underscore = r#"{"_id":10,"username":"gamer1","password":"pw","active":1,"vip":0}"#;
        let acc_plain = r#"{"id":11,"username":"gamer2","password":"pw","active":1,"vip":0}"#;
        let parsed1 = parse_account_line(acc_underscore).unwrap();
        let parsed2 = parse_account_line(acc_plain).unwrap();
        assert_eq!(parsed1.0.id, AccountId(10));
        assert_eq!(parsed2.0.id, AccountId(11));

        let clan_underscore = r#"{"_id":5,"name":"Clan1","max_member":10,"members":[]}"#;
        let clan_plain = r#"{"id":6,"name":"Clan2","max_member":10,"members":[]}"#;
        assert_eq!(
            parse_clan_line(clan_underscore).unwrap().id,
            nro_domain::ClanId(5)
        );
        assert_eq!(
            parse_clan_line(clan_plain).unwrap().id,
            nro_domain::ClanId(6)
        );

        let consign_underscore = r#"{"_id":100,"player_id":1,"tab":0,"item_id":457,"gold_price":10,"ruby_price":0,"quantity":1,"options":[],"listed_at_ms":1000}"#;
        let consign_plain = r#"{"id":101,"player_id":1,"tab":0,"item_id":457,"gold_price":10,"ruby_price":0,"quantity":1,"options":[],"listed_at_ms":1000}"#;
        assert_eq!(parse_consignment_line(consign_underscore).unwrap().id, 100);
        assert_eq!(parse_consignment_line(consign_plain).unwrap().id, 101);
    }
}
