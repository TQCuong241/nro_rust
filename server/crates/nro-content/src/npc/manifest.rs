use nro_domain::NpcTemplateId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NpcCategory {
    StaticDialogue,
    Transport,
    Shop,
    Quest,
    HomeElder,
    StatefulCombine,
    StatefulMinigame,
    WorldNonInteractive,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NpcManifestEntry {
    pub npc_id: NpcTemplateId,
    pub java_class: &'static str,
    pub category: NpcCategory,
    pub description: &'static str,
}

#[must_use]
pub fn get_npc_category(npc_id: i16) -> NpcCategory {
    match npc_id {
        5 | 10 | 11 | 12 | 24 | 25 | 26 | 42 | 44 => NpcCategory::Transport,
        3 | 4 | 7 | 8 | 9 | 16 | 30 | 35 => NpcCategory::Shop,
        14 | 15 | 20 | 27 | 28 | 45 | 54 | 55 | 56 | 57 | 62 => NpcCategory::Quest,
        17..=19 => NpcCategory::HomeElder,
        21 | 31 | 33 | 34 | 41 | 64 | 65 => NpcCategory::StatefulCombine,
        29 | 39 | 46..=53 => NpcCategory::StatefulMinigame,
        _ => NpcCategory::StaticDialogue,
    }
}
