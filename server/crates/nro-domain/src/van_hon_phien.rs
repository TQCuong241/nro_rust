use crate::{ItemOption, ItemStack, ItemTemplateId, PlayerSnapshot};

pub const COSTUME_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1813);
pub const BANNER_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1814);
pub const LY_MO_UYEN_COSTUME_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1815);
pub const NHAN_HOANG_CO_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1821);
pub const NHAN_HOANG_CO_ICON_ID: i16 = 22_815;
pub const NHAN_HOANG_CO_FLAG_BAG_ID: i16 = 145;
pub const NHAN_HOANG_CO_FRAME_FIRST_ICON_ID: i16 = 22_816;
pub const NHAN_HOANG_CO_FRAME_COUNT: i16 = 12;
pub const VUONG_LAM_VIP_COSTUME_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1823);
pub const VUONG_LAM_VIP_ICON_ID: i16 = 22_828;
pub const VUONG_LAM_VIP_HEAD_PART_ID: i16 = 2352;
pub const VUONG_LAM_VIP_BODY_PART_ID: i16 = 2353;
pub const VUONG_LAM_VIP_LEG_PART_ID: i16 = 2354;
pub const VUONG_LAM_VIP_PARTS: (i16, i16, i16) = (
    VUONG_LAM_VIP_HEAD_PART_ID,
    VUONG_LAM_VIP_BODY_PART_ID,
    VUONG_LAM_VIP_LEG_PART_ID,
);
pub const VUONG_LAM_VIP_BODY_FIRST_ICON_ID: i16 = 22_829;
pub const KILL_COUNT_OPTION_ID: i16 = i16::MAX;
pub const PROGRESS_OPTION_ID: i16 = 277;
pub const KILLS_PER_TIER: i32 = 1_000;
pub const MAX_KILLS: i32 = 10_000;
const COSTUME_SLOT: u16 = 5;
const BANNER_SLOT: u16 = 8;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Bonuses {
    pub stat_percent: i64,
    pub critical_damage_percent: i64,
    pub critical_chance: i64,
    pub leech_percent: i64,
}

#[must_use]
pub fn is_vuong_lam_costume(template_id: ItemTemplateId) -> bool {
    matches!(
        template_id,
        COSTUME_TEMPLATE_ID | VUONG_LAM_VIP_COSTUME_TEMPLATE_ID
    )
}

#[must_use]
pub fn is_vuong_lam_vip_combo(player: &PlayerSnapshot) -> bool {
    let has_costume = player.equipment.iter().any(|item| {
        item.slot == COSTUME_SLOT && is_vuong_lam_costume(item.template_id) && item.quantity > 0
    });
    let has_nhan_hoang_co = player.equipment.iter().any(|item| {
        item.slot == BANNER_SLOT
            && item.template_id == NHAN_HOANG_CO_TEMPLATE_ID
            && item.quantity > 0
    });
    let pet_fused_with_ly_mo_uyen = player.pet.as_ref().is_some_and(|pet| {
        pet.fusion_type != 0
            && pet.equipment.iter().any(|item| {
                item.slot == COSTUME_SLOT
                    && item.template_id == LY_MO_UYEN_COSTUME_TEMPLATE_ID
                    && item.quantity > 0
            })
    });
    has_costume && has_nhan_hoang_co && pet_fused_with_ly_mo_uyen
}

#[must_use]
pub fn equipped_banner(equipment: &[ItemStack]) -> Option<&ItemStack> {
    equipment.get(equipped_banner_index(equipment)?)
}

pub fn equipped_banner_mut(equipment: &mut [ItemStack]) -> Option<&mut ItemStack> {
    let index = equipped_banner_index(equipment)?;
    equipment.get_mut(index)
}

fn equipped_banner_index(equipment: &[ItemStack]) -> Option<usize> {
    if !equipment.iter().any(|item| {
        item.slot == COSTUME_SLOT && is_vuong_lam_costume(item.template_id) && item.quantity > 0
    }) {
        return None;
    }
    equipment.iter().position(|item| {
        item.slot == BANNER_SLOT
            && matches!(
                item.template_id,
                BANNER_TEMPLATE_ID | NHAN_HOANG_CO_TEMPLATE_ID
            )
            && item.quantity > 0
    })
}

#[must_use]
pub fn kill_count_from_options(options: &[ItemOption]) -> i32 {
    options
        .iter()
        .find(|option| option.option_id == KILL_COUNT_OPTION_ID)
        .or_else(|| {
            options
                .iter()
                .find(|option| option.option_id == PROGRESS_OPTION_ID)
        })
        .map_or(0, |option| option.param.clamp(0, MAX_KILLS))
}

#[must_use]
pub fn kill_count(banner: &ItemStack) -> i32 {
    if banner.template_id == NHAN_HOANG_CO_TEMPLATE_ID {
        return MAX_KILLS;
    }
    if banner.template_id != BANNER_TEMPLATE_ID {
        return 0;
    }
    kill_count_from_options(&banner.options)
}

pub fn record_kill(banner: &mut ItemStack) -> i32 {
    if banner.template_id != BANNER_TEMPLATE_ID {
        return 0;
    }
    let next = kill_count(banner).saturating_add(1).min(MAX_KILLS);
    if let Some(option) = banner
        .options
        .iter_mut()
        .find(|option| option.option_id == KILL_COUNT_OPTION_ID)
    {
        option.param = next;
        return next;
    }
    banner.options.push(ItemOption {
        option_id: KILL_COUNT_OPTION_ID,
        param: next,
    });
    next
}

pub const NHAN_HOANG_CO_BASE_OPTIONS: [(i16, i32); 4] = [
    (50, 25),  // Sức đánh +25%
    (77, 25),  // HP +25%
    (103, 25), // KI +25%
    (5, 15),   // +15% sức đánh chí mạng
];

/// Ensures Nhân Hoàng Cờ (`1821`) has at least its base stats (+25% SD/HP/KI, +15% STCM).
pub fn apply_nhan_hoang_co_base_options(options: &mut Vec<ItemOption>) {
    for &(option_id, target_param) in &NHAN_HOANG_CO_BASE_OPTIONS {
        if let Some(existing) = options
            .iter_mut()
            .find(|option| option.option_id == option_id)
        {
            if existing.param < target_param {
                existing.param = target_param;
            }
        } else {
            options.push(ItemOption {
                option_id,
                param: target_param,
            });
        }
    }
}

/// Evolves a fully charged Vạn Hồn Phiên (`10_000` kills) into Nhân Hoàng Cờ (`1821`).
pub fn try_evolve_to_nhan_hoang_co(banner: &mut ItemStack) -> bool {
    if banner.template_id != BANNER_TEMPLATE_ID || kill_count(banner) < MAX_KILLS {
        return false;
    }
    banner.template_id = NHAN_HOANG_CO_TEMPLATE_ID;
    banner.options.retain(|option| {
        option.option_id != KILL_COUNT_OPTION_ID && option.option_id != PROGRESS_OPTION_ID
    });
    apply_nhan_hoang_co_base_options(&mut banner.options);
    true
}

#[must_use]
pub fn bonuses(equipment: &[ItemStack]) -> Bonuses {
    let Some(banner) = equipped_banner(equipment) else {
        return Bonuses::default();
    };
    if banner.template_id == NHAN_HOANG_CO_TEMPLATE_ID {
        return Bonuses {
            stat_percent: 55,
            critical_damage_percent: 40,
            critical_chance: 15,
            leech_percent: 15,
        };
    }
    let tiers = i64::from(kill_count(banner) / KILLS_PER_TIER);
    Bonuses {
        stat_percent: 15 + tiers * 3,
        critical_damage_percent: tiers * 3,
        critical_chance: tiers,
        leech_percent: tiers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{derive_equipment_stats, equipment_technique_bonuses};

    fn item(slot: u16, template_id: ItemTemplateId) -> ItemStack {
        ItemStack {
            slot,
            template_id,
            quantity: 1,
            created_at_ms: 0,
            options: Vec::new(),
        }
    }

    #[test]
    fn both_items_must_be_equipped_by_the_same_wearer() {
        let banner = item(BANNER_SLOT, BANNER_TEMPLATE_ID);
        let costume = item(COSTUME_SLOT, COSTUME_TEMPLATE_ID);
        assert_eq!(bonuses(&[banner.clone()]), Bonuses::default());
        assert_eq!(bonuses(&[costume.clone()]), Bonuses::default());
        let wrong_slot = item(BANNER_SLOT - 1, BANNER_TEMPLATE_ID);
        assert_eq!(bonuses(&[costume.clone(), wrong_slot]), Bonuses::default());
        assert_eq!(bonuses(&[costume, banner]).stat_percent, 15);
    }

    #[test]
    fn complete_kill_tiers_grant_points_and_combat_effects() {
        let mut banner = item(BANNER_SLOT, BANNER_TEMPLATE_ID);
        for expected in 1..KILLS_PER_TIER * 2 {
            assert_eq!(record_kill(&mut banner), expected);
        }
        let mut equipment = [item(COSTUME_SLOT, COSTUME_TEMPLATE_ID), banner];
        assert_eq!(bonuses(&equipment).stat_percent, 18);
        let banner = equipped_banner_mut(&mut equipment).unwrap();
        assert_eq!(record_kill(banner), 2_000);

        for is_player in [true, false] {
            let stats = derive_equipment_stats(100, 200, 300, 0, 5, &equipment, is_player);
            assert_eq!(stats.max_hp, 121);
            assert_eq!(stats.max_mp, 242);
            assert_eq!(stats.attack, 363);
            assert_eq!(stats.defense, 0);
            assert_eq!(stats.critical, 7);
        }
        let technique = equipment_technique_bonuses(&equipment);
        assert_eq!(technique.critical_damage_percent, 60);
        assert_eq!(technique.hp_leech_percent, 20);
        assert_eq!(technique.mp_leech_percent, 20);
    }

    #[test]
    fn evolve_to_nhan_hoang_co_upgrades_base_stats_to_25_and_15_crit_damage() {
        let mut banner = item(BANNER_SLOT, BANNER_TEMPLATE_ID);
        banner.options = vec![
            ItemOption { option_id: 50, param: 15 },
            ItemOption { option_id: 77, param: 15 },
            ItemOption { option_id: 103, param: 15 },
            ItemOption { option_id: 5, param: 10 },
            ItemOption { option_id: 174, param: 2026 },
            ItemOption { option_id: KILL_COUNT_OPTION_ID, param: MAX_KILLS },
        ];
        assert!(try_evolve_to_nhan_hoang_co(&mut banner));
        assert_eq!(banner.template_id, NHAN_HOANG_CO_TEMPLATE_ID);
        assert!(banner.options.iter().any(|o| o.option_id == 50 && o.param == 25));
        assert!(banner.options.iter().any(|o| o.option_id == 77 && o.param == 25));
        assert!(banner.options.iter().any(|o| o.option_id == 103 && o.param == 25));
        assert!(banner.options.iter().any(|o| o.option_id == 5 && o.param == 15));
        assert!(banner.options.iter().any(|o| o.option_id == 174 && o.param == 2026));
        assert!(!banner.options.iter().any(|o| o.option_id == KILL_COUNT_OPTION_ID || o.option_id == PROGRESS_OPTION_ID));
    }

    #[test]
    fn kill_count_and_bonuses_cap_at_ten_thousand_kills() {
        let mut banner = item(BANNER_SLOT, BANNER_TEMPLATE_ID);
        banner.options.push(ItemOption {
            option_id: KILL_COUNT_OPTION_ID,
            param: MAX_KILLS - 1,
        });
        assert_eq!(record_kill(&mut banner), MAX_KILLS);
        assert_eq!(record_kill(&mut banner), MAX_KILLS);
        assert_eq!(kill_count(&banner), MAX_KILLS);

        // Even legacy/corrupted values above MAX_KILLS clamp cleanly to 10_000 (tier 10).
        banner.options[0].param = 50_000;
        assert_eq!(kill_count(&banner), MAX_KILLS);
        let equipment = [item(COSTUME_SLOT, COSTUME_TEMPLATE_ID), banner];
        assert_eq!(
            bonuses(&equipment),
            Bonuses {
                stat_percent: 45,
                critical_damage_percent: 30,
                critical_chance: 10,
                leech_percent: 10,
            }
        );
    }
}
