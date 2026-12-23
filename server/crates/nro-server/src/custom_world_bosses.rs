use crate::boss_rewards::{BossDropOwner, BossRewardDrop, BossRewardOutcome, RewardRng};
use nro_content::{
    LegacyAppearType, LegacyBossManifest, LegacyBossPhase, LegacyBossSkill, LegacyBossType,
};
use nro_data::GameCatalog;
use nro_domain::{
    Gender, ItemOption, ItemTemplateId,
    santa_consumables::PUMPKIN_CAPSULE_TEMPLATE_ID,
    van_hon_phien::{
        BANNER_TEMPLATE_ID, COSTUME_TEMPLATE_ID, LY_MO_UYEN_COSTUME_TEMPLATE_ID,
        PROGRESS_OPTION_ID,
    },
    world_boss_rewards::{
        ANGEL_GEAR_BY_PLANET, DESTRUCTION_GEAR_BY_PLANET, DIVINE_SKH_CHOICE_CAPSULE_ID,
        VIP_DRAGON_BALL_SPECS, planet_index, skh_choices_for_planet,
    },
};

pub(crate) const VUONG_LAM_BOSS_ID: i32 = -4_000_024;
pub(crate) const LY_MO_UYEN_BOSS_ID: i32 = -4_000_025;
pub(crate) const LUFFY_BOSS_ID: i32 = -4_000_026;
pub(crate) const WORLD_BOSS_100B_ID: i32 = -4_000_027;

pub(crate) const VUONG_LAM_SOURCE: &str = "nro.chill.VuongLam";
pub(crate) const LY_MO_UYEN_SOURCE: &str = "nro.chill.LyMoUyen";
pub(crate) const LUFFY_SOURCE: &str = "nro.chill.Luffy";
pub(crate) const WORLD_BOSS_100B_SOURCE: &str = "nro.chill.WorldBoss100B";

pub(crate) const LUFFY_COSTUME_ID: ItemTemplateId = ItemTemplateId(1817);
pub(crate) const RESPAWN_DELAY_MS: u64 = 300_000;
pub(crate) const WORLD_BOSS_100B_RESPAWN_DELAY_MS: u64 = 1_800_000;
pub(crate) const WORLD_BOSS_ANGEL_SKH_CHANCE_PERCENT: u32 = 20;
pub(crate) const VAN_HON_PHIEN_CHANCE_PERCENT: u32 = 50;
pub(crate) const PUMPKIN_CAPSULE_BOSS_CHANCE_PERCENT: u32 = 50;

const ROAMING_MAPS: &[i32] = &[
    6, 10, 13, 19, 20, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38,
];

const BOSS_SKILLS: &[LegacyBossSkill] = &[
    LegacyBossSkill {
        template_id: 4,
        point: 7,
        cooldown_min_ms: 1_000,
        cooldown_max_ms: 1_000,
    },
    LegacyBossSkill {
        template_id: 1,
        point: 7,
        cooldown_min_ms: 4_000,
        cooldown_max_ms: 4_000,
    },
];

pub(crate) static VUONG_LAM_MANIFEST: LegacyBossManifest = LegacyBossManifest {
    source: VUONG_LAM_SOURCE,
    legacy_id: VUONG_LAM_BOSS_ID,
    boss_type: LegacyBossType::Default,
    notify_disabled: false,
    zone_01_spawn_disabled: true,
    phases: &[LegacyBossPhase {
        source_key: "VUONG_LAM",
        name: "Vương Lâm",
        gender: 0,
        outfit: &[2340, 2341, 2342, 144, 96, -1],
        attack: 35_000,
        hp: &[1_000_000_000],
        map_ids: ROAMING_MAPS,
        skills: BOSS_SKILLS,
        start_chat: &["Thuận giả vi phàm, nghịch giả vi tiên!"],
        middle_chat: &["Vạn Hồn Phiên, hiện thân!"],
        end_chat: &["Hẹn gặp lại nơi tiên giới..."],
        rest_seconds: 300,
        appear_type: LegacyAppearType::Default,
        companions: &[LY_MO_UYEN_BOSS_ID],
        dynamic_stats: false,
    }],
};

pub(crate) static LY_MO_UYEN_MANIFEST: LegacyBossManifest = LegacyBossManifest {
    source: LY_MO_UYEN_SOURCE,
    legacy_id: LY_MO_UYEN_BOSS_ID,
    boss_type: LegacyBossType::Default,
    notify_disabled: true,
    zone_01_spawn_disabled: true,
    phases: &[LegacyBossPhase {
        source_key: "LY_MO_UYEN",
        name: "Lý Mộ Uyển",
        gender: 0,
        outfit: &[2343, 2344, 2345, -1, 60, -1],
        attack: 25_000,
        hp: &[500_000_000],
        map_ids: ROAMING_MAPS,
        skills: BOSS_SKILLS,
        start_chat: &["Vương Lâm ca ca, muội luôn bên huynh!"],
        middle_chat: &["Đừng hòng làm hại Vương Lâm!"],
        end_chat: &["Đợi muội..."],
        rest_seconds: 300,
        appear_type: LegacyAppearType::AppearWithAnother,
        companions: &[],
        dynamic_stats: false,
    }],
};

pub(crate) static LUFFY_MANIFEST: LegacyBossManifest = LegacyBossManifest {
    source: LUFFY_SOURCE,
    legacy_id: LUFFY_BOSS_ID,
    boss_type: LegacyBossType::Default,
    notify_disabled: false,
    zone_01_spawn_disabled: true,
    phases: &[LegacyBossPhase {
        source_key: "LUFFY_GEAR4",
        name: "Luffy Gear 4",
        gender: 0,
        outfit: &[2349, 2350, 2351, -1, 95, -1],
        attack: 30_000,
        hp: &[1_000_000_000],
        map_ids: ROAMING_MAPS,
        skills: BOSS_SKILLS,
        start_chat: &["Ta sẽ trở thành Vua Hải Tặc!"],
        middle_chat: &["Gomu Gomu no... Kong Gun!"],
        end_chat: &["Hừ, ngươi mạnh đấy!"],
        rest_seconds: 300,
        appear_type: LegacyAppearType::Default,
        companions: &[],
        dynamic_stats: false,
    }],
};

pub(crate) static WORLD_BOSS_100B_MANIFEST: LegacyBossManifest = LegacyBossManifest {
    source: WORLD_BOSS_100B_SOURCE,
    legacy_id: WORLD_BOSS_100B_ID,
    boss_type: LegacyBossType::Default,
    notify_disabled: false,
    zone_01_spawn_disabled: true,
    phases: &[LegacyBossPhase {
        source_key: "WORLD_BOSS_100B",
        name: "Boss Thế Giới",
        gender: 0,
        outfit: &[508, 509, 510, -1, 14, -1],
        attack: 80_000,
        hp: &[100_000_000_000],
        map_ids: ROAMING_MAPS,
        skills: BOSS_SKILLS,
        start_chat: &["Ta là Boss Thế Giới! Kẻ nào đủ bản lĩnh hãy bước lên!"],
        middle_chat: &["Sức mạnh hủy diệt vũ trụ!"],
        end_chat: &["Khá lắm... 30 phút nữa ta sẽ trở lại!"],
        rest_seconds: 1_800,
        appear_type: LegacyAppearType::Default,
        companions: &[],
        dynamic_stats: false,
    }],
};

pub(crate) const ALL_MANIFESTS: [&LegacyBossManifest; 4] = [
    &VUONG_LAM_MANIFEST,
    &LY_MO_UYEN_MANIFEST,
    &LUFFY_MANIFEST,
    &WORLD_BOSS_100B_MANIFEST,
];

#[must_use]
pub(crate) const fn is_roaming_custom_boss(boss_id: i32) -> bool {
    matches!(
        boss_id,
        VUONG_LAM_BOSS_ID | LUFFY_BOSS_ID | WORLD_BOSS_100B_ID
    )
}

#[must_use]
pub(crate) fn is_custom_boss(boss_id: i32) -> bool {
    matches!(
        boss_id,
        VUONG_LAM_BOSS_ID | LY_MO_UYEN_BOSS_ID | LUFFY_BOSS_ID | WORLD_BOSS_100B_ID
    )
}

/// Base stat options matching Vạn Hồn Phiên (1814) in shop + initial soul-charge progress line.
pub(crate) fn van_hon_phien_boss_drop_options() -> Vec<ItemOption> {
    vec![
        ItemOption {
            option_id: 50,
            param: 15,
        },
        ItemOption {
            option_id: 77,
            param: 15,
        },
        ItemOption {
            option_id: 103,
            param: 15,
        },
        ItemOption {
            option_id: 5,
            param: 10,
        },
        ItemOption {
            option_id: 174,
            param: 2026,
        },
        ItemOption {
            option_id: PROGRESS_OPTION_ID,
            param: 0,
        },
    ]
}

/// Builds 30% SD / HP / KI + 5 distinct random combat options + expiry from 7 days to permanent.
pub(crate) fn roll_special_costume_options(rng: &mut RewardRng) -> Vec<ItemOption> {
    let mut options = vec![
        ItemOption {
            option_id: 50,
            param: 30,
        },
        ItemOption {
            option_id: 77,
            param: 30,
        },
        ItemOption {
            option_id: 103,
            param: 30,
        },
    ];

    // Pool of 9 strong NRO combat/utility options; pick 5 distinct lines!
    let mut pool: Vec<(i16, i32, i32)> = vec![
        (5, 5, 15),   // +% Sức đánh chí mạng
        (14, 2, 10),  // Chí mạng +%
        (94, 5, 20),  // Giáp +%
        (95, 5, 15),  // Biến #% tấn công thành HP
        (96, 5, 15),  // Biến #% tấn công thành KI
        (97, 5, 15),  // Phản #% sát thương
        (101, 10, 30), // +% TN,SM
        (108, 5, 15), // #% Né đòn
        (117, 5, 15), // Đẹp +% SĐ cho mình và người xung quanh
    ];
    for _ in 0..5 {
        if pool.is_empty() {
            break;
        }
        let idx = usize::try_from(rng.range_i32(0, pool.len() as i32 - 1)).unwrap_or(0);
        let (opt_id, min_val, max_val) = pool.swap_remove(idx);
        options.push(ItemOption {
            option_id: opt_id,
            param: rng.range_i32(min_val, max_val),
        });
    }

    // Expiry from 7 days to permanent: 20% permanent (no option 93), otherwise 7..=30 days
    if !rng.chance(20, 100) {
        let days = match rng.range_i32(0, 3) {
            0 => 7,
            1 => 14,
            2 => 21,
            _ => 30,
        };
        options.push(ItemOption {
            option_id: 93,
            param: days,
        });
    }

    options
}

pub(crate) const SPECIAL_COSTUME_BONUS_OPTION_IDS: [i16; 9] = [5, 14, 94, 95, 96, 97, 101, 108, 117];

/// Rolls 5 distinct high-tier combat options (elevated minimums, no low rolls) for VIP Trụ Cột or rerolls.
pub(crate) fn roll_vip_costume_bonus_options(rng: &mut RewardRng) -> Vec<ItemOption> {
    let mut pool: Vec<(i16, i32, i32)> = vec![
        (5, 10, 15),   // +% Sức đánh chí mạng
        (14, 6, 10),   // Chí mạng +%
        (94, 12, 20),  // Giáp +%
        (95, 10, 15),  // Biến #% tấn công thành HP
        (96, 10, 15),  // Biến #% tấn công thành KI
        (97, 10, 15),  // Phản #% sát thương
        (101, 20, 30), // +% TN,SM
        (108, 10, 15), // #% Né đòn
        (117, 10, 15), // Đẹp +% SĐ cho mình và người xung quanh
    ];
    let mut options = Vec::with_capacity(5);
    for _ in 0..5 {
        if pool.is_empty() {
            break;
        }
        let idx = usize::try_from(rng.range_i32(0, pool.len() as i32 - 1)).unwrap_or(0);
        let (opt_id, min_val, max_val) = pool.swap_remove(idx);
        options.push(ItemOption {
            option_id: opt_id,
            param: rng.range_i32(min_val, max_val),
        });
    }
    options
}

/// Builds a permanent VIP Trụ Cột reward (7/7 collection): 35–40% SD/HP/KI + 5 distinct high-tier options.
pub(crate) fn roll_vip_noel_costume_options(rng: &mut RewardRng) -> Vec<ItemOption> {
    let mut options = vec![
        ItemOption {
            option_id: 50,
            param: rng.range_i32(35, 40),
        },
        ItemOption {
            option_id: 77,
            param: rng.range_i32(35, 40),
        },
        ItemOption {
            option_id: 103,
            param: rng.range_i32(35, 40),
        },
    ];
    options.extend(roll_vip_costume_bonus_options(rng));
    options
}

/// Rolls 1 Special Awakening option prioritized by the character's planet:
/// - 70% from the character's planet pool (Earth / Namek / Saiyan incl. Saiyan Tank)
/// - 30% from the Shared pool (Boss damage, All-skill CD reduction, Special crit damage)
/// Value tiers: 60% Normal, 30% Rare, 10% Mythic (returns `is_mythic = true`).
pub(crate) fn roll_special_awakening_option(
    gender: nro_domain::Gender,
    rng: &mut RewardRng,
) -> (
    ItemOption,
    &'static nro_domain::costume_awakening::SpecialOptionSpec,
    bool,
) {
    use nro_domain::costume_awakening::{SHARED_SPECIAL_OPTIONS, planet_special_options};
    let pool = if rng.chance(70, 100) {
        planet_special_options(gender)
    } else {
        &SHARED_SPECIAL_OPTIONS
    };
    let idx = usize::try_from(rng.range_i32(0, pool.len() as i32 - 1)).unwrap_or(0);
    let spec = &pool[idx];
    let tier_roll = rng.range_i32(0, 99);
    let (param, is_mythic) = if tier_roll >= 90 {
        (rng.range_i32(spec.mythic_min, spec.max), true)
    } else if tier_roll >= 60 {
        let low = (spec.normal_max() + 1).min(spec.rare_max());
        (rng.range_i32(low, spec.rare_max()), false)
    } else {
        (rng.range_i32(spec.min, spec.normal_max()), false)
    };
    (
        ItemOption {
            option_id: spec.option_id,
            param,
        },
        spec,
        is_mythic,
    )
}

/// Rolls 1 random Hủy Diệt equipment piece (`650..=662`) matching the killer's planet
/// with a random valid Activation Set (SKH).
pub(crate) fn roll_destruction_piece_for_gender(
    gender: Gender,
    rng: &mut RewardRng,
) -> (ItemTemplateId, Vec<ItemOption>, &'static str) {
    let planet = planet_index(gender);
    let slot = usize::try_from(rng.range_i32(0, 4)).unwrap_or(0);
    let template_id = ItemTemplateId(DESTRUCTION_GEAR_BY_PLANET[planet][slot]);
    let stat = match slot {
        0 => ItemOption {
            option_id: 47,
            param: rng.range_i32(1_200, 2_100),
        },
        1 => ItemOption {
            option_id: 22,
            param: rng.range_i32(60, 80),
        },
        2 => ItemOption {
            option_id: 0,
            param: rng.range_i32(8_500, 11_000),
        },
        3 => ItemOption {
            option_id: 23,
            param: rng.range_i32(59, 82),
        },
        _ => ItemOption {
            option_id: 14,
            param: rng.range_i32(12, 18),
        },
    };
    let choices = skh_choices_for_planet(planet as u8);
    let set_idx = usize::try_from(rng.range_i32(0, (choices.len() - 1) as i32)).unwrap_or(0);
    let set = &choices[set_idx];
    let mut options = Vec::with_capacity(3 + set.option_ids.len());
    options.push(ItemOption {
        option_id: 21,
        param: 80,
    });
    options.push(stat);
    for &opt_id in set.option_ids {
        options.push(ItemOption {
            option_id: opt_id,
            param: 0,
        });
    }
    options.push(ItemOption {
        option_id: 30,
        param: 0,
    });
    (template_id, options, set.label)
}

/// Rolls 1 random Ngọc Rồng 1–7 sao VIP (`1842..=1848`) carrying its slot-8 stat option.
pub(crate) fn roll_vip_dragon_ball(rng: &mut RewardRng) -> (ItemTemplateId, Vec<ItemOption>) {
    let idx = usize::try_from(rng.range_i32(0, (VIP_DRAGON_BALL_SPECS.len() - 1) as i32))
        .unwrap_or(0);
    let spec = &VIP_DRAGON_BALL_SPECS[idx];
    (
        ItemTemplateId(spec.template_id),
        vec![ItemOption {
            option_id: spec.option_id,
            param: spec.param,
        }],
    )
}

/// Rolls 1 random Thiên Sứ equipment piece (`1048..=1062`) matching the killer's planet
/// with a random valid Activation Set (SKH) and elevated Thiên Sứ base stats.
pub(crate) fn roll_angel_skh_piece_for_gender(
    gender: Gender,
    rng: &mut RewardRng,
) -> (ItemTemplateId, Vec<ItemOption>, &'static str) {
    let planet = planet_index(gender);
    let slot = usize::try_from(rng.range_i32(0, 4)).unwrap_or(0);
    let template_id = ItemTemplateId(ANGEL_GEAR_BY_PLANET[planet][slot]);
    let stat = match slot {
        0 => ItemOption {
            option_id: 47,
            param: rng.range_i32(2_200, 3_200),
        },
        1 => ItemOption {
            option_id: 22,
            param: rng.range_i32(90, 125),
        },
        2 => ItemOption {
            option_id: 0,
            param: rng.range_i32(11_500, 15_000),
        },
        3 => ItemOption {
            option_id: 23,
            param: rng.range_i32(90, 125),
        },
        _ => ItemOption {
            option_id: 14,
            param: rng.range_i32(18, 25),
        },
    };
    let choices = skh_choices_for_planet(planet as u8);
    let set_idx = usize::try_from(rng.range_i32(0, (choices.len() - 1) as i32)).unwrap_or(0);
    let set = &choices[set_idx];
    let mut options = Vec::with_capacity(3 + set.option_ids.len());
    options.push(ItemOption {
        option_id: 21,
        param: 80,
    });
    options.push(stat);
    for &opt_id in set.option_ids {
        options.push(ItemOption {
            option_id: opt_id,
            param: 0,
        });
    }
    options.push(ItemOption {
        option_id: 30,
        param: 0,
    });
    (template_id, options, set.label)
}

pub(crate) fn roll_rewards(
    catalog: &GameCatalog,
    boss_id: i32,
    phase_index: usize,
    seed: u64,
    item_drop_rate_percent: u16,
    pumpkin_bonus: bool,
    killer_gender: Gender,
) -> BossRewardOutcome {
    let mut outcome = BossRewardOutcome::default();
    if phase_index != 0 {
        return outcome;
    }
    let mut rng = RewardRng::from_seed(seed);
    let mut push = |template_id: ItemTemplateId, quantity: i32, x_offset: i16, options: Vec<ItemOption>| {
        if catalog.items.contains_key(&template_id) {
            outcome.drops.push(BossRewardDrop {
                template_id,
                quantity,
                x_offset,
                owner: BossDropOwner::Killer,
                options,
            });
        }
    };

    match boss_id {
        VUONG_LAM_BOSS_ID => {
            // 1. Cải trang Vương Lâm (30% SD, HP, KI + 5 random lines + 7d..permanent)
            let costume_opts = roll_special_costume_options(&mut rng);
            push(COSTUME_TEMPLATE_ID, 1, -40, costume_opts);
            // 2. Ngọc Rồng 1 sao (14) & 2 sao (15)
            push(ItemTemplateId(14), 1, -18, Vec::new());
            push(ItemTemplateId(15), 1, 0, Vec::new());
            // 3. 50% rơi Vạn Hồn Phiên (1814) với đầy đủ chỉ số gốc + dòng tích hồn
            if rng.chance(
                VAN_HON_PHIEN_CHANCE_PERCENT * u32::from(item_drop_rate_percent),
                10_000,
            ) {
                push(
                    BANNER_TEMPLATE_ID,
                    1,
                    22,
                    van_hon_phien_boss_drop_options(),
                );
            }
            // 4. Capsule Bí Ngô (50%)
            if pumpkin_bonus && rng.chance(
                PUMPKIN_CAPSULE_BOSS_CHANCE_PERCENT * u32::from(item_drop_rate_percent),
                10_000,
            ) {
                push(PUMPKIN_CAPSULE_TEMPLATE_ID, 1, 42, Vec::new());
            }
        }
        LY_MO_UYEN_BOSS_ID => {
            // Cải trang Lý Mộ Uyển (30% SD, HP, KI + 5 random lines + 7d..permanent)
            let costume_opts = roll_special_costume_options(&mut rng);
            push(LY_MO_UYEN_COSTUME_TEMPLATE_ID, 1, -24, costume_opts);
            push(ItemTemplateId(15), 1, 0, Vec::new());
            if pumpkin_bonus && rng.chance(35 * u32::from(item_drop_rate_percent), 10_000) {
                push(PUMPKIN_CAPSULE_TEMPLATE_ID, 1, 24, Vec::new());
            }
        }
        LUFFY_BOSS_ID => {
            // Cải trang Luffy Gear 4 (30% SD, HP, KI + 5 random lines + 7d..permanent)
            let costume_opts = roll_special_costume_options(&mut rng);
            push(LUFFY_COSTUME_ID, 1, -30, costume_opts);
            push(ItemTemplateId(15), 1, 0, Vec::new());
            if pumpkin_bonus && rng.chance(
                PUMPKIN_CAPSULE_BOSS_CHANCE_PERCENT * u32::from(item_drop_rate_percent),
                10_000,
            ) {
                push(PUMPKIN_CAPSULE_TEMPLATE_ID, 1, 30, Vec::new());
            }
        }
        WORLD_BOSS_100B_ID => {
            // 1. 100% — 1 món trang bị Hủy Diệt có Set Kích Hoạt ngẫu nhiên theo hành tinh người kết liễu.
            let (hd_id, hd_opts, hd_set_label) =
                roll_destruction_piece_for_gender(killer_gender, &mut rng);
            push(hd_id, 1, -48, hd_opts);
            let hd_name = catalog
                .items
                .get(&hd_id)
                .map_or("Trang bị Hủy Diệt", |t| t.name.as_str());
            outcome.notices.push(format!(
                "Boss Thế Giới rơi {hd_name} (Set {hd_set_label}), Ngọc Rồng VIP và Capsule Thần Linh SKH Tự Chọn!"
            ));
            // 2. 100% — 1 viên Ngọc Rồng 1–7 sao VIP (dùng nạm ô Sao Pha Lê thứ 8).
            let (vip_db_id, vip_db_opts) = roll_vip_dragon_ball(&mut rng);
            push(vip_db_id, 1, -16, vip_db_opts);
            // 3. 100% — 1 Capsule Thần Linh SKH Tự Chọn (1849).
            push(DIVINE_SKH_CHOICE_CAPSULE_ID, 1, 16, Vec::new());
            // 4. 20% — 1 món trang bị Thiên Sứ có Set Kích Hoạt ngẫu nhiên theo hành tinh.
            if rng.chance(WORLD_BOSS_ANGEL_SKH_CHANCE_PERCENT, 100) {
                let (angel_id, angel_opts, set_label) =
                    roll_angel_skh_piece_for_gender(killer_gender, &mut rng);
                push(angel_id, 1, 48, angel_opts);
                let angel_name = catalog
                    .items
                    .get(&angel_id)
                    .map_or("Trang bị Thiên Sứ", |t| t.name.as_str());
                outcome.notices.push(format!(
                    "Chúc mừng! Boss Thế Giới đã rơi thêm {angel_name} (Set {set_label})!"
                ));
            }
            return outcome;
        }
        _ => {}
    }

    // Drop Đá Tẩy Dòng Ẩn (12%) & Đá Thức Tỉnh (6%) from custom world bosses.
    if rng.chance(12 * u32::from(item_drop_rate_percent), 10_000) {
        push(
            nro_domain::costume_awakening::REFORGE_STONE_TEMPLATE_ID,
            1,
            -52,
            Vec::new(),
        );
    }
    if rng.chance(6 * u32::from(item_drop_rate_percent), 10_000) {
        push(
            nro_domain::costume_awakening::AWAKENING_STONE_TEMPLATE_ID,
            1,
            52,
            Vec::new(),
        );
    }

    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn van_hon_phien_boss_drop_includes_base_stats_and_progress() {
        let opts = van_hon_phien_boss_drop_options();
        assert!(opts.iter().any(|o| o.option_id == 50 && o.param == 15));
        assert!(opts.iter().any(|o| o.option_id == 77 && o.param == 15));
        assert!(opts.iter().any(|o| o.option_id == 103 && o.param == 15));
        assert!(opts.iter().any(|o| o.option_id == 5 && o.param == 10));
        assert!(opts.iter().any(|o| o.option_id == 174 && o.param == 2026));
        assert!(
            opts.iter()
                .any(|o| o.option_id == PROGRESS_OPTION_ID && o.param == 0)
        );
    }

    #[test]
    fn special_costume_always_has_30_percent_core_stats_and_five_distinct_random_lines() {
        for seed in 1..=200_u64 {
            let mut rng = RewardRng::from_seed(seed);
            let opts = roll_special_costume_options(&mut rng);
            assert!(opts.iter().any(|o| o.option_id == 50 && o.param == 30));
            assert!(opts.iter().any(|o| o.option_id == 77 && o.param == 30));
            assert!(opts.iter().any(|o| o.option_id == 103 && o.param == 30));
            let non_expiry_non_core: Vec<i16> = opts
                .iter()
                .filter(|o| !matches!(o.option_id, 50 | 77 | 103 | 93))
                .map(|o| o.option_id)
                .collect();
            assert_eq!(non_expiry_non_core.len(), 5, "seed {seed}");
            let unique: std::collections::BTreeSet<i16> =
                non_expiry_non_core.iter().copied().collect();
            assert_eq!(unique.len(), 5, "duplicate random option on seed {seed}");
            if let Some(exp) = opts.iter().find(|o| o.option_id == 93) {
                assert!(exp.param >= 7 && exp.param <= 30);
            }
        }
    }
}
