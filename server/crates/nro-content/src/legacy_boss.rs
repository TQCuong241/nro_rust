use nro_data::GameCatalog;
use nro_domain::{MapId, SkillTemplateId};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LegacyBossType {
    Default,
    Yardart,
    Final,
    SkillSummoned,
    Broly,
    AnTrom,
    PlayerClone,
    Dungeon,
    RedRibbonDungeon,
    TreasureDungeon,
    SnakeWayDungeon,
    GasDungeon,
    MidAutumnEvent,
    HalloweenEvent,
    ChristmasEvent,
    HungVuongEvent,
    LunarNewYearEvent,
    VuLanEvent,
    ValentineEvent,
    Normal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LegacyAppearType {
    Default,
    AppearWithAnother,
    AnotherLevel,
    CallByAnother,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LegacyBossSkill {
    pub template_id: i32,
    pub point: i32,
    pub cooldown_min_ms: i64,
    pub cooldown_max_ms: i64,
}

impl LegacyBossSkill {
    pub const USE_LEVEL_COOLDOWN_MS: i64 = -1;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LegacyBossPhase {
    pub source_key: &'static str,
    pub name: &'static str,
    pub gender: i32,
    pub outfit: &'static [i32],
    pub attack: i64,
    pub hp: &'static [i64],
    pub map_ids: &'static [i32],
    pub skills: &'static [LegacyBossSkill],
    pub start_chat: &'static [&'static str],
    pub middle_chat: &'static [&'static str],
    pub end_chat: &'static [&'static str],
    pub rest_seconds: i64,
    pub appear_type: LegacyAppearType,
    pub companions: &'static [i32],
    pub dynamic_stats: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LegacyBossManifest {
    pub source: &'static str,
    pub legacy_id: i32,
    pub boss_type: LegacyBossType,
    pub notify_disabled: bool,
    pub zone_01_spawn_disabled: bool,
    pub phases: &'static [LegacyBossPhase],
}

include!("boss_manifest_generated.rs");

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LegacyBossCatalog {
    manifests: Vec<&'static LegacyBossManifest>,
    phase_count: usize,
    dynamic_phase_count: usize,
    missing_map_references: usize,
    unresolved_skill_references: usize,
}

impl LegacyBossCatalog {
    #[must_use]
    pub fn from_catalog(catalog: &GameCatalog) -> Self {
        let mut result = Self {
            manifests: GENERATED_LEGACY_BOSSES.iter().collect(),
            ..Self::default()
        };
        let mut counted_skills = HashSet::new();
        for manifest in &result.manifests {
            result.phase_count = result.phase_count.saturating_add(manifest.phases.len());
            for phase in manifest.phases {
                if phase.dynamic_stats {
                    result.dynamic_phase_count = result.dynamic_phase_count.saturating_add(1);
                }
                for map_id in phase.map_ids {
                    if *map_id >= 0
                        && i16::try_from(*map_id)
                            .ok()
                            .is_some_and(|id| !catalog.maps.contains_key(&MapId(id)))
                    {
                        result.missing_map_references =
                            result.missing_map_references.saturating_add(1);
                    }
                }
                if !phase.dynamic_stats {
                    for skill in phase.skills {
                        let key = (skill.template_id, skill.point);
                        let resolved = skill.template_id >= 0
                            && i16::try_from(skill.template_id)
                                .ok()
                                .zip(u8::try_from(skill.point).ok())
                                .is_some_and(|(template_id, point)| {
                                    catalog
                                        .skill_level_any_class(SkillTemplateId(template_id), point)
                                        .is_some()
                                });
                        if counted_skills.insert(key) && !resolved {
                            result.unresolved_skill_references =
                                result.unresolved_skill_references.saturating_add(1);
                        }
                    }
                }
            }
        }
        result
    }

    #[must_use]
    pub fn manifests(&self) -> &[&'static LegacyBossManifest] {
        &self.manifests
    }

    #[must_use]
    pub fn manifest_for_id(&self, legacy_id: i32) -> Option<&'static LegacyBossManifest> {
        self.manifests
            .iter()
            .copied()
            .find(|manifest| manifest.legacy_id == legacy_id)
            .or_else(|| {
                let prototype_id = match legacy_id {
                    -11..=-9 => -8,
                    _ => return None,
                };
                self.manifests
                    .iter()
                    .copied()
                    .find(|manifest| manifest.legacy_id == prototype_id)
            })
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.manifests.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.manifests.is_empty()
    }

    #[must_use]
    pub fn phase_count(&self) -> usize {
        self.phase_count
    }

    #[must_use]
    pub fn dynamic_phase_count(&self) -> usize {
        self.dynamic_phase_count
    }

    #[must_use]
    pub fn missing_map_references(&self) -> usize {
        self.missing_map_references
    }

    #[must_use]
    pub fn unresolved_skill_references(&self) -> usize {
        self.unresolved_skill_references
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::GameCatalog;

    #[test]
    fn boss_java_reference_generated_skill_profiles() {
        let catalog = LegacyBossCatalog::from_catalog(&GameCatalog::default());
        let fixture = include_str!("../../nro-world/testdata/boss_skill_profiles_java.tsv");
        let mut checked = 0;
        for (profile, boss_id) in [("robot", -8), ("treasure", -6)] {
            let phase = &catalog
                .manifests()
                .iter()
                .find(|manifest| manifest.legacy_id == boss_id)
                .unwrap()
                .phases[0];
            let rows = fixture
                .lines()
                .skip(1)
                .filter(|row| row.starts_with(profile))
                .collect::<Vec<_>>();
            assert_eq!(phase.skills.len(), rows.len(), "{profile}");
            for (index, (skill, row)) in phase.skills.iter().zip(rows).enumerate() {
                let fields = row.split('\t').collect::<Vec<_>>();
                assert_eq!(fields[1].parse::<usize>().unwrap(), index);
                assert_eq!(
                    (
                        skill.template_id,
                        skill.point,
                        skill.cooldown_min_ms,
                        skill.cooldown_max_ms
                    ),
                    (
                        fields[2].parse::<i32>().unwrap(),
                        fields[3].parse::<i32>().unwrap(),
                        fields[4].parse::<i64>().unwrap(),
                        fields[4].parse::<i64>().unwrap()
                    ),
                    "{row}"
                );
                assert_eq!(fields[7], "true", "{row}");
                checked += 1;
            }
        }
        assert_eq!(checked, 30);
    }

    #[test]
    fn boss_java_reference_restored_static_array_slots() {
        let fixture = include_str!("../../nro-world/testdata/boss_skill_static_arrays_java.tsv");
        let mut pairs = HashSet::new();
        let mut profiles = HashSet::new();
        for row in fixture.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            let template_id = fields[2].parse::<i32>().unwrap();
            let point = fields[3].parse::<i32>().unwrap();
            assert_eq!(fields[1].parse::<i32>().unwrap() + 1, point, "{row}");
            assert_eq!(fields[4], "-1", "{row}");
            assert_eq!(fields[5].parse::<i32>().unwrap(), 5_000 + point, "{row}");
            assert_eq!(fields[7], "true", "{row}");
            pairs.insert((template_id, point));
            profiles.insert(fields[0]);
        }
        assert_eq!((profiles.len(), pairs.len()), (8, 56));
        let catalog = LegacyBossCatalog::from_catalog(&GameCatalog::default());
        let mut restored_phases = 0;
        let mut restored_slots = 0;
        for manifest in catalog.manifests() {
            for phase in manifest.phases {
                let defaults = phase
                    .skills
                    .iter()
                    .filter(|skill| skill.cooldown_min_ms == LegacyBossSkill::USE_LEVEL_COOLDOWN_MS)
                    .collect::<Vec<_>>();
                if defaults.is_empty() {
                    continue;
                }
                restored_phases += 1;
                for skill in defaults {
                    assert_eq!(
                        skill.cooldown_max_ms,
                        LegacyBossSkill::USE_LEVEL_COOLDOWN_MS
                    );
                    assert!(
                        pairs.contains(&(skill.template_id, skill.point)),
                        "{}: {}",
                        manifest.legacy_id,
                        phase.source_key
                    );
                    restored_slots += 1;
                }
            }
        }
        assert_eq!((restored_phases, restored_slots), (47, 658));
    }

    #[test]
    fn boss_java_reference_awn_clan_generated_skill_profiles() {
        let catalog = LegacyBossCatalog::from_catalog(&GameCatalog::default());
        let fixture = include_str!("../../nro-world/testdata/awn_clan_skills_java.tsv");
        let mut checked = 0;
        for row in fixture.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 7, "{row}");
            let boss_id = fields[1].parse::<i32>().unwrap();
            let slot = fields[2].parse::<usize>().unwrap();
            let manifest = catalog.manifest_for_id(boss_id).unwrap();
            assert_eq!(
                manifest.source,
                format!("nro.boss.Anw.BossOfTheGangs.{}", fields[0])
            );
            assert_eq!(manifest.phases.len(), 1);
            let phase = &manifest.phases[0];
            assert_eq!(phase.skills.len(), 42, "{row}");
            assert!(!phase.dynamic_stats, "{row}");
            let skill = &phase.skills[slot];
            let cooldown = fields[5].parse::<i64>().unwrap();
            assert_eq!(
                (
                    skill.template_id,
                    skill.point,
                    skill.cooldown_min_ms,
                    skill.cooldown_max_ms
                ),
                (
                    fields[3].parse::<i32>().unwrap(),
                    fields[4].parse::<i32>().unwrap(),
                    cooldown,
                    cooldown
                ),
                "{row}"
            );
            assert_eq!(fields[6], "3", "{row}");
            checked += 1;
        }
        assert_eq!(checked, 210);
    }

    #[test]
    fn generated_manifest_keeps_java_boss_inventory_and_phases() {
        let catalog = LegacyBossCatalog::from_catalog(&GameCatalog::default());
        assert_eq!(catalog.len(), 337);
        assert_eq!(catalog.phase_count(), 364);
        assert_eq!(catalog.dynamic_phase_count(), 44);
        assert!(catalog.manifests().iter().any(|manifest| {
            manifest.legacy_id == -1
                && manifest
                    .phases
                    .iter()
                    .any(|phase| phase.name.contains("Broly"))
        }));
    }

    #[test]
    fn boss_java_reference_robot_family_keeps_exact_prototype_and_unknown_ids() {
        let catalog = LegacyBossCatalog::from_catalog(&GameCatalog::default());
        for boss_id in [-8, -9, -10, -11] {
            let manifest = catalog.manifest_for_id(boss_id).unwrap();
            assert_eq!(manifest.legacy_id, -8);
            assert_eq!(manifest.source, "boss.boss_manifest.RedRibbonHQ.RobotVeSi");
        }
        assert_eq!(catalog.manifest_for_id(-6).unwrap().legacy_id, -6);
        assert_eq!(catalog.manifest_for_id(-15).unwrap().legacy_id, -15);
        assert!(catalog.manifest_for_id(-123_456_789).is_none());
        for boss_id in [-182, -181, -180, -179, -178] {
            let phase = &catalog.manifest_for_id(boss_id).unwrap().phases[0];
            assert!(!phase.dynamic_stats);
            assert_eq!(phase.skills.len(), 42);
        }
    }

    #[test]
    fn nappa_bosses_match_java_reference_parity() {
        let catalog = LegacyBossCatalog::from_catalog(&GameCatalog::default());

        let kuku = catalog
            .manifests()
            .iter()
            .find(|m| m.legacy_id == -20)
            .expect("Kuku (-20) missing");
        assert_eq!(kuku.source, "boss.boss_manifest.Nappa.Kuku");
        assert!(kuku.notify_disabled);
        assert!(kuku.zone_01_spawn_disabled);
        assert_eq!(kuku.phases.len(), 1);
        let k_phase = &kuku.phases[0];
        assert_eq!(k_phase.name, "Kuku");
        assert_eq!(k_phase.gender, 2);
        assert_eq!(k_phase.outfit, &[159, 160, 161, -1, -1, -1]);
        assert_eq!(k_phase.attack, 9000);
        assert_eq!(k_phase.hp, &[12_000_000]);
        assert_eq!(k_phase.map_ids, &[68, 69, 70, 71, 72]);
        assert_eq!(k_phase.rest_seconds, 600);
        assert_eq!(k_phase.skills.len(), 2);
        assert_eq!(k_phase.skills[0].template_id, 3);
        assert_eq!(k_phase.skills[0].point, 3);
        assert_eq!(k_phase.skills[0].cooldown_min_ms, 1000);
        assert_eq!(k_phase.skills[1].template_id, 17);
        assert_eq!(k_phase.skills[1].point, 7);
        assert_eq!(k_phase.skills[1].cooldown_min_ms, 1000);

        let map_dau_dinh = catalog
            .manifests()
            .iter()
            .find(|m| m.legacy_id == -21)
            .expect("Mập Đầu Đinh (-21) missing");
        assert_eq!(map_dau_dinh.source, "boss.boss_manifest.Nappa.MapDauDinh");
        assert!(map_dau_dinh.notify_disabled);
        assert!(map_dau_dinh.zone_01_spawn_disabled);
        assert_eq!(map_dau_dinh.phases.len(), 1);
        let m_phase = &map_dau_dinh.phases[0];
        assert_eq!(m_phase.name, "Mập Đầu Đinh");
        assert_eq!(m_phase.gender, 2);
        assert_eq!(m_phase.outfit, &[165, 166, 167, -1, -1, -1]);
        assert_eq!(m_phase.attack, 10000);
        assert_eq!(m_phase.hp, &[13_000_000]);
        assert_eq!(m_phase.map_ids, &[63, 64, 65, 66, 67]);
        assert_eq!(m_phase.rest_seconds, 600);
        assert_eq!(m_phase.skills.len(), 2);
        assert_eq!(m_phase.skills[0].template_id, 4);
        assert_eq!(m_phase.skills[0].point, 7);
        assert_eq!(m_phase.skills[0].cooldown_min_ms, 1000);
        assert_eq!(m_phase.skills[1].template_id, 5);
        assert_eq!(m_phase.skills[1].point, 7);
        assert_eq!(m_phase.skills[1].cooldown_min_ms, 10000);

        let rambo = catalog
            .manifests()
            .iter()
            .find(|m| m.legacy_id == -22)
            .expect("Rambo (-22) missing");
        assert_eq!(rambo.source, "boss.boss_manifest.Nappa.Rambo");
        assert!(rambo.notify_disabled);
        assert!(rambo.zone_01_spawn_disabled);
        assert_eq!(rambo.phases.len(), 1);
        let r_phase = &rambo.phases[0];
        assert_eq!(r_phase.name, "Rambo");
        assert_eq!(r_phase.gender, 2);
        assert_eq!(r_phase.outfit, &[162, 163, 164, -1, -1, -1]);
        assert_eq!(r_phase.attack, 12400);
        assert_eq!(r_phase.hp, &[15_000_000]);
        assert_eq!(r_phase.map_ids, &[74, 75, 76, 77]);
        assert_eq!(r_phase.rest_seconds, 600);
        assert_eq!(r_phase.skills.len(), 2);
        assert_eq!(r_phase.skills[0].template_id, 1);
        assert_eq!(r_phase.skills[0].point, 7);
        assert_eq!(r_phase.skills[0].cooldown_min_ms, 10000);
        assert_eq!(r_phase.skills[1].template_id, 1);
        assert_eq!(r_phase.skills[1].point, 1);
        assert_eq!(r_phase.skills[1].cooldown_min_ms, 1000);
    }
}
