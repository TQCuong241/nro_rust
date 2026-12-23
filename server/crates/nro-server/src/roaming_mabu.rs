use crate::boss_rewards::{BossDropOwner, BossRewardDrop, BossRewardOutcome, RewardRng};
use nro_content::{
    LegacyAppearType, LegacyBossManifest, LegacyBossPhase, LegacyBossSkill, LegacyBossType,
};
use nro_data::GameCatalog;
use nro_domain::{ItemTemplateId, MapId, ZoneId};

pub(crate) const BOSS_ID: i32 = -4_000_023;
pub(crate) const SOURCE: &str = "nro.chill.RoamingMabu";
pub(crate) const HEAD_ICON_ID: i32 = 4197;
pub(crate) const RESPAWN_DELAY_MS: u64 = 300_000;
pub(crate) const EGG_CHANCE_PERCENT: u32 = 30;
pub(crate) const COSTUME_CHANCE_PERCENT: u32 = 5;
pub(crate) const EGG_ID: ItemTemplateId = ItemTemplateId(568);
pub(crate) const COSTUME_ID: ItemTemplateId = ItemTemplateId(1601);

pub(crate) static MANIFEST: LegacyBossManifest = LegacyBossManifest {
    source: SOURCE,
    legacy_id: BOSS_ID,
    boss_type: LegacyBossType::Default,
    notify_disabled: false,
    zone_01_spawn_disabled: true,
    phases: &[LegacyBossPhase {
        source_key: "ROAMING_MABU",
        name: "Mabư",
        gender: 0,
        outfit: &[421, 422, 423, -1, -1, -1],
        attack: 20_000,
        hp: &[1_000_000_000],
        map_ids: &[
            6, 10, 13, 19, 20, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38,
        ],
        skills: &[
            LegacyBossSkill {
                template_id: 4,
                point: 7,
                cooldown_min_ms: 1_000,
                cooldown_max_ms: 1_000,
            },
            LegacyBossSkill {
                template_id: 1,
                point: 7,
                cooldown_min_ms: 5_000,
                cooldown_max_ms: 5_000,
            },
        ],
        start_chat: &["Hạ ta có cơ hội nhận trứng Mabư!"],
        middle_chat: &["Cho ta xem sức mạnh của ngươi!"],
        end_chat: &["Ta sẽ quay lại!"],
        rest_seconds: 300,
        appear_type: LegacyAppearType::Default,
        companions: &[],
        dynamic_stats: false,
    }],
};

pub(crate) fn candidate_maps(catalog: &GameCatalog) -> Vec<MapId> {
    MANIFEST.phases[0]
        .map_ids
        .iter()
        .filter_map(|id| i16::try_from(*id).ok())
        .map(MapId)
        .filter(|id| {
            catalog.maps.get(id).is_some_and(|map| {
                (0..=2).contains(&map.planet)
                    && map.map_type == 0
                    && map.zones > 0
                    && map.mob_spawns.iter().any(|spawn| spawn.max_hp >= 1_500)
            })
        })
        .collect()
}

pub(crate) fn spawn_location(
    catalog: &GameCatalog,
    previous_map: Option<MapId>,
    seed: u64,
) -> Option<(MapId, ZoneId)> {
    crate::world_bosses::random_spawn_location(catalog, candidate_maps(catalog), previous_map, seed)
}

pub(crate) fn roll_rewards(
    catalog: &GameCatalog,
    phase_index: usize,
    seed: u64,
    item_drop_rate_percent: u16,
) -> BossRewardOutcome {
    let mut outcome = BossRewardOutcome::default();
    if phase_index != 0 {
        return outcome;
    }
    let mut rng = RewardRng::from_seed(seed);
    let mut push = |template_id, quantity, x_offset| {
        if catalog.items.contains_key(&template_id) {
            outcome.drops.push(BossRewardDrop {
                template_id,
                quantity,
                x_offset,
                owner: BossDropOwner::Killer,
                options: Vec::new(),
            });
        }
    };
    if rng.chance(
        EGG_CHANCE_PERCENT * u32::from(item_drop_rate_percent),
        10_000,
    ) {
        push(EGG_ID, 1, -36);
    }
    push(ItemTemplateId(nro_services::GOLD_BAR_TEMPLATE_ID), 1, -12);
    let coins = 10 + (seed.rotate_left(17) % 11) as i32;
    push(nro_services::mob_farm::CHILL_COIN_TEMPLATE_ID, coins, 12);
    if rng.chance(
        COSTUME_CHANCE_PERCENT * u32::from(item_drop_rate_percent),
        10_000,
    ) {
        push(COSTUME_ID, 1, 36);
    }
    outcome
}

#[cfg(test)]
mod tests;
