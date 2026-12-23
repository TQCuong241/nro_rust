use nro_content::LegacyBossManifest;
use nro_data::GameCatalog;
use nro_domain::{
    Gender, ItemOption, ItemTemplateId, LearnedSkill, PetSnapshot, PetStatus, PlayerId,
    PlayerSnapshot, SkillTemplateId,
};


#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BossDropOwner {
    Killer,
    Public,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BossRewardDrop {
    pub template_id: ItemTemplateId,
    pub quantity: i32,
    pub x_offset: i16,
    pub owner: BossDropOwner,
    pub options: Vec<ItemOption>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BossPetReward {
    pub pet: PetSnapshot,
    pub chat: String,
    pub notice: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct BossRewardOutcome {
    pub drops: Vec<BossRewardDrop>,
    pub pet_reward: Option<BossPetReward>,
    pub notices: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BossRewardContext {
    pub owner_id: PlayerId,
    pub phase_index: usize,
    pub killed_by_pet: bool,
    pub pumpkin_bonus: bool,
    pub now_ms: u64,
}

#[must_use]
#[allow(clippy::too_many_lines)]
#[cfg(test)]
pub(crate) fn roll_boss_rewards(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    manifest: &LegacyBossManifest,
    context: BossRewardContext,
) -> BossRewardOutcome {
    roll_boss_rewards_with_rate(catalog, player, manifest, context, 100)
}

#[must_use]
#[allow(clippy::too_many_lines)]
pub(crate) fn roll_boss_rewards_with_rate(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    manifest: &LegacyBossManifest,
    context: BossRewardContext,
    item_drop_rate_percent: u16,
) -> BossRewardOutcome {
    let mut rng = RewardRng::new(manifest.legacy_id, context);
    rng.drop_rate_percent = item_drop_rate_percent;
    let mut outcome = BossRewardOutcome::default();
    let source = manifest.source;

    match source {
        "boss.boss_manifest.Android.Android13"
        | "boss.boss_manifest.Android.Android14"
        | "boss.boss_manifest.Android.Android15" => {
            android_time_drop(catalog, &mut outcome.drops, &mut rng, false);
        }
        "boss.boss_manifest.Android.Android19"
        | "boss.boss_manifest.Android.DrKore"
        | "boss.boss_manifest.Android.KingKong"
        | "boss.boss_manifest.Android.Pic"
        | "boss.boss_manifest.Android.Poc"
        | "boss.boss_manifest.Cell.XENCON1"
        | "boss.boss_manifest.Cell.XENCON2"
        | "boss.boss_manifest.Cell.XENCON3"
        | "boss.boss_manifest.Cell.XENCON4"
        | "boss.boss_manifest.Cell.XENCON5"
        | "boss.boss_manifest.Cell.XENCON6"
        | "boss.boss_manifest.Cell.XENCON7" => {
            android_time_drop(catalog, &mut outcome.drops, &mut rng, true);
        }
        "boss.boss_manifest.Cell.XenBoHung" => {
            push_drop(catalog, &mut outcome.drops, 16, 1, 0, Vec::new());
            secret_book_shower(catalog, &mut outcome.drops, &mut rng, 5, 50);
        }
        "boss.boss_manifest.Cell.SieuBoHung" => {
            secret_book_shower(catalog, &mut outcome.drops, &mut rng, 5, 50);
        }
        "boss.boss_manifest.Black.BlackGoku" => {
            if player.main_task.id == 31
                && !player.inventory.iter().any(|item| item.template_id == ItemTemplateId(992) && item.quantity > 0)
            {
                push_drop(catalog, &mut outcome.drops, 992, 1, 0, Vec::new());
            }
            if rng.drop_chance(15, 100) {
                push_heavenly_drop(catalog, &mut outcome.drops, &mut rng, BossDropOwner::Killer);
            }
            secret_book_shower(catalog, &mut outcome.drops, &mut rng, 5, 50);
        }
        "boss.boss_manifest.Cooler.Cooler" => {
            push_drop(catalog, &mut outcome.drops, 702, 1, 0, vec![option(93, 30)]);
            cooler_bonus(catalog, &mut outcome.drops, &mut rng);
        }
        "boss.boss_manifest.Cumber.Cumber" => {
            if rng.drop_chance(15, 100) {
                push_heavenly_drop(catalog, &mut outcome.drops, &mut rng, BossDropOwner::Killer);
            }
            let phase_head = manifest
                .phases
                .get(context.phase_index)
                .and_then(|phase| phase.outfit.first())
                .copied();
            if phase_head == Some(1_311) {
                push_drop(
                    catalog,
                    &mut outcome.drops,
                    1_274,
                    1,
                    rng.range_i16(-15, 15),
                    vec![
                        option(50, 20),
                        option(77, 20),
                        option(103, 20),
                        option(117, 15),
                        option(93, rng.range_i32(1, 5)),
                    ],
                );
            }
        }
        "boss.boss_manifest.Cuong.CuongBro" => {
            if rng.drop_chance(40, 100) {
                push_heavenly_drop(catalog, &mut outcome.drops, &mut rng, BossDropOwner::Killer);
            }
            secret_book_shower(catalog, &mut outcome.drops, &mut rng, 50, 50);
        }
        "boss.boss_manifest.GoldenFrieza.GoldenFrieza" => {
            golden_frieza_reward(catalog, &mut outcome.drops, &mut rng);
        }
        "boss.boss_manifest.Frieza.Fide" => {
            if rng.drop_chance(15, 100) {
                push_drop(
                    catalog,
                    &mut outcome.drops,
                    rng.range_i16(16, 19),
                    1,
                    0,
                    Vec::new(),
                );
            }
            standard_legacy_boss_bonus(catalog, &mut outcome.drops, &mut rng);
        }
        "boss.boss_manifest.GinyuForce.SO1"
        | "boss.boss_manifest.GinyuForce.SO2"
        | "boss.boss_manifest.GinyuForce.SO3"
        | "boss.boss_manifest.GinyuForce.SO4"
        | "boss.boss_manifest.GinyuForce.TDT" => {
            if context.phase_index != 1 {
                standard_legacy_boss_bonus(catalog, &mut outcome.drops, &mut rng);
            }
        }
        "boss.boss_manifest.Nappa.Kuku"
        | "boss.boss_manifest.Nappa.MapDauDinh"
        | "boss.boss_manifest.Nappa.Rambo" => {
            standard_legacy_boss_bonus(catalog, &mut outcome.drops, &mut rng);
        }
        "boss.boss_manifest.Earth.BUJIN" => {
            bojack_reward(catalog, &mut outcome.drops, &mut rng, 423, false, true);
        }
        "boss.boss_manifest.Earth.KOGU" => {
            bojack_reward(catalog, &mut outcome.drops, &mut rng, 424, false, false);
        }
        "boss.boss_manifest.Earth.ZANGYA" => {
            bojack_reward(catalog, &mut outcome.drops, &mut rng, 425, false, false);
        }
        "boss.boss_manifest.Earth.BIDO" => {
            bojack_reward(catalog, &mut outcome.drops, &mut rng, 426, false, false);
        }
        "boss.boss_manifest.Earth.BOJACK" => {
            bojack_reward(catalog, &mut outcome.drops, &mut rng, 427, true, false);
        }
        "boss.boss_manifest.Earth.SUPER_BOJACK" => {
            bojack_reward(catalog, &mut outcome.drops, &mut rng, 428, true, false);
        }
        "boss.boss_manifest.Commeson.NhanBan" => {
            push_drop(
                catalog,
                &mut outcome.drops,
                638,
                1,
                0,
                vec![option(93, 30), option(30, 0)],
            );
        }
        // HalloweenEvent (BiMa, Doi, MaTroi) and TrungThuEvent (KhiDot) pure drops
        // are now managed via data/mongodb/drop_rules.json and rolled in combat runtime.
        "boss.boss_manifest.RedRibbonHQ.NinjaAoTim"
        | "boss.boss_manifest.RedRibbonHQ.NinjaClone"
        | "boss.boss_manifest.RedRibbonHQ.RobotVeSi"
        | "boss.boss_manifest.RedRibbonHQ.TrungUyThep"
        | "boss.boss_manifest.RedRibbonHQ.TrungUyTrang" => {
            push_drop(
                catalog,
                &mut outcome.drops,
                rng.range_i16(16, 20),
                1,
                0,
                Vec::new(),
            );
        }
        "boss.boss_manifest.RedRibbonHQ.TrungUyXanhLo" => {
            push_drop(
                catalog,
                &mut outcome.drops,
                rng.range_i16(16, 20),
                1,
                0,
                Vec::new(),
            );
            push_drop(
                catalog,
                &mut outcome.drops,
                611,
                rng.range_i32(1, 2),
                0,
                Vec::new(),
            );
        }
        "boss.boss_manifest.SnakeWay.SAIBAMEN" | "boss.boss_manifest.SnakeWay.NADIC" => {
            push_drop(catalog, &mut outcome.drops, 19, 1, 0, Vec::new());
        }
        "boss.boss_manifest.SnakeWay.CADICH" => {
            if rng.drop_chance(50, 100) {
                push_drop(
                    catalog,
                    &mut outcome.drops,
                    459,
                    1,
                    0,
                    vec![
                        option(112, 80),
                        option(93, 90),
                        option(20, rng.range_i32(0, 9_999)),
                    ],
                );
                push_drop(catalog, &mut outcome.drops, 706, 1, 0, Vec::new());
            }
        }
        "boss.boss_manifest.TreasureUnderSea.TrungUyXanhLo" => {
            push_drop(catalog, &mut outcome.drops, 705, 1, 0, Vec::new());
        }
        "boss.boss_manifest.MajinBuu12H.Mabu" => {
            let count = rng.range_i32(2, 3);
            for index in 0..count {
                push_drop(
                    catalog,
                    &mut outcome.drops,
                    521,
                    1,
                    rng.range_i16(-50, 50)
                        .saturating_mul(i16::try_from(index).unwrap_or(0)),
                    vec![option(1, 30)],
                );
            }
            outcome.notices.push(
                "Thưởng cộng thêm của Mabư 12h cần điểm fightMabu.pointPercent từ phụ bản đang chạy"
                    .to_owned(),
            );
        }
        "boss.boss_manifest.MajinBuu12H.BuiBui"
        | "boss.boss_manifest.MajinBuu12H.BuiBui2"
        | "boss.boss_manifest.MajinBuu12H.Cadic"
        | "boss.boss_manifest.MajinBuu12H.Drabura"
        | "boss.boss_manifest.MajinBuu12H.Drabura2"
        | "boss.boss_manifest.MajinBuu12H.Goku"
        | "boss.boss_manifest.MajinBuu12H.Yacon" => {
            outcome.notices.push(
                "Thưởng +10 điểm fightMabu cần trạng thái phụ bản Mabư 12h đang chạy".to_owned(),
            );
        }
        "boss.boss_manifest.MajinBuu12H.Drabura3" => {
            outcome.notices.push(
                "Thưởng +20 điểm fightMabu cần trạng thái phụ bản Mabư 12h đang chạy".to_owned(),
            );
        }
        "boss.boss_manifest.MajinBuu14H.Mabu2H" => {
            if rng.drop_chance(15, 100) {
                push_heavenly_drop(catalog, &mut outcome.drops, &mut rng, BossDropOwner::Killer);
            }
        }
        "boss.boss_manifest.MajinBuu14H.SuperBu" => {
            if rng.drop_chance(15, 100) {
                push_heavenly_drop(catalog, &mut outcome.drops, &mut rng, BossDropOwner::Public);
            }
        }
        _ if source.starts_with("boss.boss_manifest.Yardart.") => {
            if rng.drop_chance(1, 5) {
                push_drop(
                    catalog,
                    &mut outcome.drops,
                    590,
                    1,
                    rng.range_i16(-10, 10),
                    vec![option(31, 1)],
                );
            }
        }
        "boss.boss_manifest.AnTrom.AnTrom" | "boss.boss_manifest.AnTrom.AnTromTV" => {
            outcome.notices.push(
                "Phần vàng của Ăn Trộm chỉ rơi khi boss đã trộm được vàng trong lúc chiến đấu"
                    .to_owned(),
            );
        }
        "boss.boss_manifest.HungVuongEvent.SonTinh" => {
            push_drop(
                catalog,
                &mut outcome.drops,
                422,
                1,
                0,
                vec![
                    option(77, rng.range_i32(20, 30)),
                    option(103, rng.range_i32(20, 30)),
                    option(50, rng.range_i32(20, 30)),
                    option(94, rng.range_i32(10, 15)),
                    option(14, rng.range_i32(2, 10)),
                    option(106, rng.range_i32(2, 10)),
                    option(154, 0),
                    option(93, rng.range_i32(1, 15)),
                ],
            );
        }
        "boss.boss_manifest.HungVuongEvent.ThuyTinh" => {
            let mut options = vec![
                option(77, rng.range_i32(20, 30)),
                option(103, rng.range_i32(20, 30)),
                option(50, rng.range_i32(20, 30)),
                option(94, rng.range_i32(12, 15)),
                option(95, rng.range_i32(12, 15)),
                option(108, rng.range_i32(2, 15)),
            ];
            if rng.chance(1, 15) {
                options.push(option(116, 0));
            }
            options.extend([option(154, 0), option(93, rng.range_i32(1, 15))]);
            push_drop(catalog, &mut outcome.drops, 421, 1, 0, options);
        }
        "boss.boss_manifest.TrungThuEvent.NhatThan" => {
            push_drop(
                catalog,
                &mut outcome.drops,
                1276,
                1,
                0,
                vec![
                    option(77, rng.range_i32(20, 30)),
                    option(103, rng.range_i32(20, 30)),
                    option(50, rng.range_i32(20, 30)),
                    option(94, rng.range_i32(20, 30)),
                    option(14, rng.range_i32(2, 12)),
                    option(108, rng.range_i32(2, 15)),
                    option(154, 0),
                    option(93, rng.range_i32(1, 15)),
                ],
            );
        }
        "boss.boss_manifest.TrungThuEvent.NguyetThan" => {
            let mut options = vec![
                option(77, rng.range_i32(20, 30)),
                option(103, rng.range_i32(20, 30)),
                option(50, rng.range_i32(20, 30)),
                option(94, rng.range_i32(20, 30)),
                option(14, rng.range_i32(2, 14)),
                option(108, rng.range_i32(2, 15)),
            ];
            if rng.chance(1, 50) {
                options.push(option(116, 0));
            }
            options.extend([option(154, 0), option(93, rng.range_i32(1, 15))]);
            push_drop(catalog, &mut outcome.drops, 1277, 1, 0, options);
        }
        "boss.boss_manifest.Broly.SuperBroly"
        | "nro.boss.list.Broly.SuperBroly"
        | "nro.boss.list.Broly.SuperBrolyZone0"
        | "nro.boss.list.Broly.SuperBrolyNew" => {
            if player.pet.is_none() {
                outcome.pet_reward = Some(normal_broly_pet(player, &mut rng));
            } else {
                outcome
                    .notices
                    .push("Bạn đã có đệ tử rồi".to_owned());
            }
        }
        "boss.boss_manifest.BossGirf.BossGirf" => match player.pet.as_ref() {
            None => outcome
                .notices
                .push("Bạn cần có đệ tử trước khi nhận đệ tử Adr Bãi biển".to_owned()),
            Some(pet) if pet.type_pet == 9 => outcome
                .notices
                .push("Bạn đã có đệ tử Adr Bãi biển".to_owned()),
            Some(pet) => {
                outcome.pet_reward = Some(special_pet(
                    player,
                    &mut rng,
                    9,
                    "$Adr Bãi biển",
                    1_500_000,
                    2_000,
                    5_000,
                    200,
                    300,
                    50,
                    100,
                    15,
                    pet.limit_power,
                    "Sư phụ ơi con đây nè!!!",
                    "Bạn đã nhận được đệ tử Adr Bãi biển",
                ));
            }
        },
        "boss.boss_manifest.BrolyVip.BrolyVip" => {
            if rng.drop_chance(crate::roaming_mabu::EGG_CHANCE_PERCENT, 100) {
                push_drop(catalog, &mut outcome.drops, 2_026, 1, 0, Vec::new());
            }
        }
        "boss.boss_manifest.DestronGas.DrLychee" | "boss.boss_manifest.DestronGas.Hatchiyack" => {
            outcome.notices.push(
                "Thưởng boss Khí Hủy Diệt cần cấp phụ bản và số người đang sống trong khu; world Rust chưa có hai trạng thái này"
                    .to_owned(),
            );
        }
        "boss.boss_manifest.Broly.Broly" => {}
        _ => {}
    }

    let eligible_event_boss = !matches!(
        source,
        "boss.boss_manifest.AnTrom.AnTrom"
            | "boss.boss_manifest.AnTrom.AnTromTV"
            | "boss.boss_manifest.Broly.Broly"
    );
    if context.pumpkin_bonus && eligible_event_boss && rng.drop_chance(25, 100) {
        push_drop(
            catalog,
            &mut outcome.drops,
            nro_domain::santa_consumables::PUMPKIN_CAPSULE_TEMPLATE_ID.0,
            1,
            rng.range_i16(-18, 18),
            Vec::new(),
        );
    }
    if eligible_event_boss {
        if rng.drop_chance(12, 100) {
            push_drop(
                catalog,
                &mut outcome.drops,
                nro_domain::costume_awakening::REFORGE_STONE_TEMPLATE_ID.0,
                1,
                rng.range_i16(-34, -12),
                Vec::new(),
            );
        }
        if rng.drop_chance(6, 100) {
            push_drop(
                catalog,
                &mut outcome.drops,
                nro_domain::costume_awakening::AWAKENING_STONE_TEMPLATE_ID.0,
                1,
                rng.range_i16(12, 34),
                Vec::new(),
            );
        }
    }

    outcome
}

fn normal_broly_pet(player: &PlayerSnapshot, rng: &mut RewardRng) -> BossPetReward {
    let initial_health = i64::from(rng.range_i32(40, 105)).saturating_mul(20);
    let initial_energy = i64::from(rng.range_i32(40, 105)).saturating_mul(20);
    let base_damage = i64::from(rng.range_i32(20, 45));
    let base_defense = rng.range_i32(9, 50);
    let base_critical = rng.range_i32(0, 2);
    BossPetReward {
        pet: build_pet(
            player,
            rng,
            0,
            "$[Broly]Đệ tử",
            1_500_000,
            initial_health,
            initial_energy,
            base_damage,
            base_defense,
            base_critical,
            0,
            6,
            4,
        ),
        chat: "Xin hãy thu nhận làm đệ tử".to_owned(),
        notice: "Bạn đã nhận được đệ tử Broly".to_owned(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn special_pet(
    player: &PlayerSnapshot,
    rng: &mut RewardRng,
    type_pet: i8,
    name: &str,
    power: i64,
    hp_minimum: i32,
    hp_maximum: i32,
    damage_minimum: i32,
    damage_maximum: i32,
    defense_minimum: i32,
    defense_maximum: i32,
    critical: i32,
    limit_power: i8,
    chat: &str,
    notice: &str,
) -> BossPetReward {
    let initial_health = i64::from(rng.range_i32(hp_minimum, hp_maximum));
    let initial_energy = i64::from(rng.range_i32(hp_minimum, hp_maximum));
    let base_damage = i64::from(rng.range_i32(damage_minimum, damage_maximum));
    let base_defense = rng.range_i32(defense_minimum, defense_maximum);
    BossPetReward {
        pet: build_pet(
            player,
            rng,
            type_pet,
            name,
            power,
            initial_health,
            initial_energy,
            base_damage,
            base_defense,
            critical,
            limit_power,
            7,
            5,
        ),
        chat: chat.to_owned(),
        notice: notice.to_owned(),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_pet(
    player: &PlayerSnapshot,
    rng: &mut RewardRng,
    type_pet: i8,
    name: &str,
    power: i64,
    initial_health: i64,
    initial_energy: i64,
    base_damage: i64,
    base_defense: i32,
    base_critical: i32,
    limit_power: i8,
    equipment_capacity: usize,
    skill_capacity: usize,
) -> PetSnapshot {
    let first_skill = SkillTemplateId(rng.pick(if nro_domain::is_admin_pet_type(type_pet) {
        &[0, 2, 4, 17, 9]
    } else {
        &[0, 2, 4]
    }));
    let mut skills = Vec::with_capacity(skill_capacity);
    skills.push(LearnedSkill {
        template_id: first_skill,
        point: 1,
        last_used_at_ms: 0,
        current_level: 0,
    });
    skills.extend((1..skill_capacity).map(|_| LearnedSkill {
        template_id: SkillTemplateId(-1),
        point: 0,
        last_used_at_ms: 0,
        current_level: 0,
    }));
    PetSnapshot {
        type_pet,
        gender: gender_code(player.gender),
        name: name.to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: i8::from(PetStatus::Follow),
        limit_power,
        power,
        potential: 0,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: initial_health,
        base_mp: initial_energy,
        base_damage,
        base_defense: i64::from(base_defense),
        base_critical,
        point_state: nro_domain::PointCalculationState::default(),
        hp: initial_health,
        mp: initial_energy,
        equipment: Vec::new(),
        equipment_capacity,
        equipment_slot_created_at_ms: vec![0; equipment_capacity],
        skills,
    }
}

const fn gender_code(gender: Gender) -> i8 {
    match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    }
}

fn android_time_drop(
    catalog: &GameCatalog,
    drops: &mut Vec<BossRewardDrop>,
    rng: &mut RewardRng,
    secret_books: bool,
) {
    if rng.drop_chance(15, 100) {
        push_drop(catalog, drops, 382, 1, 0, Vec::new());
    }
    if secret_books {
        secret_book_shower(catalog, drops, rng, 5, 50);
    }
}

fn secret_book_shower(
    catalog: &GameCatalog,
    drops: &mut Vec<BossRewardDrop>,
    rng: &mut RewardRng,
    numerator: u32,
    denominator: u32,
) {
    if !rng.drop_chance(numerator, denominator) {
        return;
    }
    let count = rng.range_i32(25, 50);
    push_drop(catalog, drops, 1_229, count, 0, Vec::new());
}

fn standard_legacy_boss_bonus(
    catalog: &GameCatalog,
    drops: &mut Vec<BossRewardDrop>,
    rng: &mut RewardRng,
) {
    if rng.drop_chance(50, 100) {
        push_drop(
            catalog,
            drops,
            1_194,
            1,
            0,
            vec![option(30, 0), option(93, 30), option(174, 2_025)],
        );
    }
    if rng.drop_chance(30, 100) {
        push_drop(
            catalog,
            drops,
            rng.range_i16(748, 751),
            1,
            0,
            vec![option(86, 0)],
        );
    }
}

fn cooler_bonus(catalog: &GameCatalog, drops: &mut Vec<BossRewardDrop>, rng: &mut RewardRng) {
    const EQUIPMENT: [i16; 13] = [
        233, 237, 241, 245, 249, 253, 257, 261, 265, 269, 273, 277, 281,
    ];
    const TIMED_ITEMS: [i16; 5] = [381, 382, 383, 384, 385];

    let equipment_drop = rng.drop_chance(20, 100);
    if equipment_drop {
        let template_id = if rng.chance(1, 5) {
            281
        } else {
            rng.pick(&EQUIPMENT)
        };
        let options = raiti_doc_12_options(template_id, rng);
        push_drop(catalog, drops, template_id, 1, 0, options);
    } else {
        let timed_item_drop = rng.drop_chance(20, 100);
        if timed_item_drop {
            push_drop(catalog, drops, rng.pick(&TIMED_ITEMS), 1, 0, Vec::new());
        }
    }
}

fn raiti_doc_12_options(template_id: i16, rng: &mut RewardRng) -> Vec<ItemOption> {
    let mut options = if matches!(template_id, 233 | 237 | 241) {
        let value = rng.range_i32(350, 470);
        vec![option(47, highlighted(rng, value))]
    } else if matches!(template_id, 245 | 249 | 253) {
        let value = rng.range_i32(20, 24);
        vec![option(22, highlighted(rng, value))]
    } else if matches!(template_id, 257 | 261 | 265) {
        let value = rng.range_i32(2_200, 2_250);
        vec![option(0, highlighted(rng, value))]
    } else if matches!(template_id, 269 | 273 | 277) {
        let value = rng.range_i32(20, 23);
        vec![option(23, highlighted(rng, value))]
    } else {
        vec![option(14, rng.range_i32(10, 12))]
    };
    options.push(option(207, 1));
    let stars = if rng.chance(70, 100) {
        3
    } else if rng.chance(4, 100) {
        rng.range_i32(5, 7)
    } else {
        rng.range_i32(3, 4)
    };
    options.push(option(107, stars));
    options
}

fn highlighted(rng: &mut RewardRng, value: i32) -> i32 {
    if rng.chance(35, 100) {
        value.saturating_mul(11) / 10
    } else {
        value
    }
}

fn push_heavenly_drop(
    catalog: &GameCatalog,
    drops: &mut Vec<BossRewardDrop>,
    rng: &mut RewardRng,
    owner: BossDropOwner,
) {
    const ARMOR: [i16; 3] = [555, 557, 559];
    const TROUSERS: [i16; 3] = [556, 558, 560];
    const GLOVES: [i16; 3] = [562, 564, 566];
    const SHOES: [i16; 3] = [563, 565, 567];
    const EXTRA_OPTIONS: [i16; 7] = [30, 34, 35, 36, 86, 87, 208];

    let (template_id, item_type) = if rng.chance(10, 100) {
        (561, 4)
    } else if rng.chance(30, 100) {
        (rng.pick(&GLOVES), 2)
    } else if rng.chance(50, 100) {
        (rng.pick(&TROUSERS), 1)
    } else if rng.chance(70, 100) {
        (rng.pick(&ARMOR), 0)
    } else {
        (rng.pick(&SHOES), 3)
    };
    let rate = rng.range_i32(100, 115);
    let mut options = match item_type {
        0 => vec![option(47, rng.range_i32(800, 900) * rate / 100)],
        1 => {
            let stat = rng.range_i32(46_000, 49_000) * rate / 100;
            vec![option(22, stat / 1_000), option(27, stat * 125 / 1_000)]
        }
        2 => vec![option(0, rng.range_i32(4_300, 4_500) * rate / 100)],
        3 => {
            let stat = rng.range_i32(46_000, 49_000) * rate / 100;
            vec![option(23, stat / 1_000), option(28, stat * 125 / 1_000)]
        }
        _ => vec![option(14, rng.range_i32(14, 17) * rate / 100)],
    };
    if rng.chance(90, 100) {
        options.push(option(rng.pick(&EXTRA_OPTIONS), 0));
    }
    options.push(option(21, rng.range_i32(15, 40)));
    push_drop_with_owner(catalog, drops, template_id, 1, 0, owner, options);
}

fn golden_frieza_reward(
    catalog: &GameCatalog,
    drops: &mut Vec<BossRewardDrop>,
    rng: &mut RewardRng,
) {
    if rng.drop_chance(50, 100) {
        push_drop(
            catalog,
            drops,
            629,
            1,
            5,
            vec![
                option(50, rng.range_i32(20, 30)),
                option(77, rng.range_i32(20, 40)),
                option(103, rng.range_i32(20, 40)),
                option(14, rng.range_i32(5, 8)),
                option(153, rng.range_i32(20, 65)),
                option(93, 7),
            ],
        );
        for index in 0..rng.range_i32(3, 10) {
            push_drop(
                catalog,
                drops,
                76,
                rng.range_i32(20_000, 30_000),
                i16::try_from(index).unwrap_or(i16::MAX).saturating_mul(10),
                Vec::new(),
            );
        }
    } else {
        for index in 0..rng.range_i32(3, 10) {
            push_drop(
                catalog,
                drops,
                77,
                rng.range_i32(10, 20),
                i16::try_from(index).unwrap_or(i16::MAX).saturating_mul(10),
                Vec::new(),
            );
        }
    }
}

fn bojack_reward(
    catalog: &GameCatalog,
    drops: &mut Vec<BossRewardDrop>,
    rng: &mut RewardRng,
    equipment_id: i16,
    wide: bool,
    fixed_ruby_quantity: bool,
) {
    for index in 0..rng.range_i32(0, 2) {
        push_drop(
            catalog,
            drops,
            821,
            rng.range_i32(1, 3),
            i16::try_from(index)
                .unwrap_or_default()
                .saturating_mul(rng.range_i16(-50, 50)),
            Vec::new(),
        );
    }
    let maximum = if wide { 15 } else { 10 };
    let positive = rng.range_i32(3, maximum);
    for index in 0..positive {
        let quantity = if fixed_ruby_quantity {
            20
        } else if wide {
            rng.range_i32(10, 20)
        } else {
            rng.range_i32(1, 20)
        };
        push_drop(
            catalog,
            drops,
            77,
            quantity,
            i16::try_from(index).unwrap_or(i16::MAX).saturating_mul(10),
            Vec::new(),
        );
    }
    let negative = rng.range_i32(3, maximum);
    for index in 1..=negative {
        let quantity = if fixed_ruby_quantity {
            20
        } else if wide {
            rng.range_i32(10, 20)
        } else {
            rng.range_i32(1, 20)
        };
        push_drop(
            catalog,
            drops,
            77,
            quantity,
            i16::try_from(index).unwrap_or(i16::MAX).saturating_mul(-10),
            Vec::new(),
        );
    }
    push_drop(
        catalog,
        drops,
        equipment_id,
        1,
        rng.range_i16(-50, 50),
        shop_item_options(catalog, equipment_id),
    );
}

fn shop_item_options(catalog: &GameCatalog, template_id: i16) -> Vec<ItemOption> {
    catalog
        .shops
        .values()
        .flat_map(|shop| &shop.tabs)
        .flat_map(|tab| &tab.offers)
        .find(|offer| offer.item_id == ItemTemplateId(template_id))
        .map(|offer| {
            offer
                .options
                .iter()
                .map(|option| ItemOption {
                    option_id: option.option_id,
                    param: option.param,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn option(option_id: i16, param: i32) -> ItemOption {
    ItemOption { option_id, param }
}

fn push_drop(
    catalog: &GameCatalog,
    drops: &mut Vec<BossRewardDrop>,
    template_id: i16,
    quantity: i32,
    x_offset: i16,
    options: Vec<ItemOption>,
) {
    push_drop_with_owner(
        catalog,
        drops,
        template_id,
        quantity,
        x_offset,
        BossDropOwner::Killer,
        options,
    );
}

fn push_drop_with_owner(
    catalog: &GameCatalog,
    drops: &mut Vec<BossRewardDrop>,
    template_id: i16,
    quantity: i32,
    x_offset: i16,
    owner: BossDropOwner,
    options: Vec<ItemOption>,
) {
    if quantity <= 0 || !catalog.items.contains_key(&ItemTemplateId(template_id)) {
        return;
    }
    drops.push(BossRewardDrop {
        template_id: ItemTemplateId(template_id),
        quantity,
        x_offset,
        owner,
        options,
    });
}

pub(crate) struct RewardRng {
    state: u64,
    drop_rate_percent: u16,
}

impl RewardRng {
    pub(crate) fn from_seed(seed: u64) -> Self {
        Self {
            state: splitmix64(seed),
            drop_rate_percent: 100,
        }
    }
    fn new(boss_id: i32, context: BossRewardContext) -> Self {
        let seed = context.now_ms
            ^ context.owner_id.0.unsigned_abs().rotate_left(11)
            ^ u64::from(boss_id.unsigned_abs()).rotate_left(29)
            ^ u64::try_from(context.phase_index)
                .unwrap_or(u64::MAX)
                .rotate_left(47)
            ^ u64::from(context.killed_by_pet);
        Self {
            state: splitmix64(seed),
            drop_rate_percent: 100,
        }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        splitmix64(self.state)
    }

    pub(crate) fn chance(&mut self, numerator: u32, denominator: u32) -> bool {
        numerator > 0
            && denominator > 0
            && self.next() % u64::from(denominator) < u64::from(numerator)
    }

    fn drop_chance(&mut self, numerator: u32, denominator: u32) -> bool {
        if self.drop_rate_percent == 100 {
            return self.chance(numerator, denominator);
        }
        numerator > 0
            && denominator > 0
            && self.next() % (u64::from(denominator) * 100)
                < u64::from(numerator) * u64::from(self.drop_rate_percent)
    }

    fn range_i16(&mut self, minimum: i16, maximum: i16) -> i16 {
        let span = i32::from(maximum) - i32::from(minimum) + 1;
        minimum + i16::try_from(self.next() % u64::try_from(span).unwrap_or(1)).unwrap_or(0)
    }

    pub(crate) fn range_i32(&mut self, minimum: i32, maximum: i32) -> i32 {
        let span = i64::from(maximum) - i64::from(minimum) + 1;
        minimum + i32::try_from(self.next() % u64::try_from(span).unwrap_or(1)).unwrap_or(0)
    }

    fn pick(&mut self, values: &[i16]) -> i16 {
        values[usize::try_from(self.next() % u64::try_from(values.len()).unwrap_or(1)).unwrap_or(0)]
    }
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_content::LegacyBossCatalog;
    use nro_domain::{AccountId, Gender};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
    use std::path::PathBuf;

    fn catalog() -> GameCatalog {
        GameCatalog::from_nosql_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"))
            .unwrap()
    }

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "bossdrop".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        repository.load_by_account(AccountId(1)).unwrap().unwrap()
    }

    fn context(seed: u64) -> BossRewardContext {
        BossRewardContext {
            owner_id: PlayerId(1),
            phase_index: 0,
            killed_by_pet: false,
            pumpkin_bonus: false,
            now_ms: seed,
        }
    }

    #[test]
    fn pumpkin_bonus_only_changes_the_seasonal_drop() {
        let catalog = catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let boss = legacy.manifests().iter()
            .find(|m| m.source.ends_with("Android.Android19")).unwrap();
        let player = player();
        let mut hits = 0;
        for seed in 0..500 {
            let original = roll_boss_rewards(&catalog, &player, boss, context(seed));
            let mut bonus = roll_boss_rewards(&catalog, &player, boss,
                BossRewardContext { pumpkin_bonus: true, ..context(seed) });
            let pumpkin = nro_domain::santa_consumables::PUMPKIN_CAPSULE_TEMPLATE_ID;
            assert!(original.drops.iter().all(|d| d.template_id != pumpkin));
            if bonus.drops.last().is_some_and(|d| d.template_id == pumpkin) {
                assert_eq!(bonus.drops.pop().unwrap().quantity, 1);
                hits += 1;
            }
            assert_eq!(original, bonus);
        }
        assert!(hits > 0 && hits < 500);
    }

    #[test]
    fn all_migrated_rules_only_emit_catalog_items_and_positive_quantities() {
        let catalog = catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let player = player();

        for manifest in legacy.manifests() {
            for seed in 0..200 {
                let outcome = roll_boss_rewards(&catalog, &player, manifest, context(seed));
                assert!(outcome.drops.iter().all(|drop| {
                    drop.quantity > 0 && catalog.items.contains_key(&drop.template_id)
                }));
            }
        }
    }

    #[test]
    fn global_drop_multiplier_does_not_change_item_option_or_type_chances() {
        let mut base = RewardRng::from_seed(42);
        let mut boosted = RewardRng::from_seed(42);
        boosted.drop_rate_percent = 300;
        for _ in 0..1_000 {
            assert_eq!(base.chance(30, 100), boosted.chance(30, 100));
            assert_eq!(base.range_i32(100, 115), boosted.range_i32(100, 115));
        }
        let mut hits = 0;
        for seed in 0..10_000 {
            let mut rng = RewardRng::from_seed(seed);
            rng.drop_rate_percent = 300;
            hits += u32::from(rng.drop_chance(15, 100));
        }
        assert!((4_250..=4_750).contains(&hits), "hits={hits}");
    }

    #[test]
    fn equipment_luck_stacks_with_clan_and_only_one_gohan_set() {
        let mut player = player();
        assert_eq!(player.effective_luck_percent(), 0);
        player.equipment = (0..5)
            .map(|slot| nro_domain::ItemStack {
                slot,
                template_id: ItemTemplateId(1),
                quantity: 1,
                created_at_ms: 0,
                options: vec![option(233, 0), option(236, 20)],
            })
            .collect();
        player.equipment[0]
            .options
            .extend([option(236, -50), option(100, 999)]);
        player.inventory.push(nro_domain::ItemStack {
            slot: 0,
            template_id: ItemTemplateId(1),
            quantity: 1,
            created_at_ms: 0,
            options: vec![option(236, 999)],
        });
        player.setup_clothes();
        player.clan_id = Some(nro_domain::ClanId(1));
        player.set_clan_bonuses(nro_domain::ClanBonuses {
            luck_percent: 100,
            ..nro_domain::ClanBonuses::default()
        });
        assert_eq!(player.effective_luck_percent(), 700);
        assert_eq!(player.effective_item_drop_rate(100), 800);
        assert_eq!(player.effective_item_drop_rate(200), 1_600);

        let mut pet = normal_broly_pet(&player, &mut RewardRng::from_seed(1)).pet;
        pet.equipment = player.equipment.clone();
        pet.setup_clothes();
        player.pet = Some(pet);
        assert_eq!(player.effective_luck_percent(), 800);
        assert_eq!(player.effective_item_drop_rate(100), 900);
        assert_eq!(player.pet.as_ref().unwrap().effective_luck_percent(), 600);

        player.equipment.clear();
        player.setup_clothes();
        assert_eq!(player.effective_luck_percent(), 700);
        player.pet = None;
        assert_eq!(player.effective_luck_percent(), 100);
        player.set_clan_bonuses(nro_domain::ClanBonuses::default());
        assert_eq!(player.effective_luck_percent(), 0);
    }

    #[test]
    fn equipment_luck_saturates_and_ignores_nonpositive_options() {
        let mut player = player();
        player.equipment.push(nro_domain::ItemStack {
            slot: 0,
            template_id: ItemTemplateId(1),
            quantity: 1,
            created_at_ms: 0,
            options: vec![option(236, -1), option(236, 0)],
        });
        assert_eq!(player.effective_luck_percent(), 0);
        assert_eq!(player.effective_item_drop_rate(100), 100);
        player.equipment[0].options = vec![option(236, i32::MAX); 3];
        assert_eq!(player.effective_luck_percent(), u16::MAX);
        assert_eq!(player.effective_item_drop_rate(u16::MAX), u16::MAX);
    }

    #[test]
    fn equipment_luck_scales_legacy_boss_item_drops_without_duplicating_rewards() {
        let catalog = catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let android = legacy
            .manifests()
            .iter()
            .find(|manifest| manifest.source.ends_with("Android.Android13"))
            .unwrap();
        let mut player = player();
        player.equipment.push(nro_domain::ItemStack {
            slot: 0,
            template_id: ItemTemplateId(1),
            quantity: 1,
            created_at_ms: 0,
            options: vec![option(236, 900)],
        });
        let mut base_misses = 0;
        for killed_by_pet in [false, true] {
            for seed in 0..128 {
                let context = BossRewardContext {
                    killed_by_pet,
                    ..context(seed)
                };
                let base = roll_boss_rewards_with_rate(&catalog, &player, android, context, 100);
                base_misses += usize::from(base.drops.is_empty());
                let boosted = roll_boss_rewards_with_rate(
                    &catalog,
                    &player,
                    android,
                    context,
                    player.effective_item_drop_rate(100),
                );
                assert_eq!(boosted.drops.len(), 1);
                assert_eq!(boosted.drops[0].template_id, ItemTemplateId(382));
                assert_eq!(boosted.drops[0].quantity, 1);
            }
        }
        assert!(base_misses > 0);
    }

    #[test]
    fn deterministic_rolls_cover_java_guaranteed_and_chance_rewards() {
        let catalog = catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let player = player();
        let cooler = legacy
            .manifests()
            .iter()
            .find(|manifest| manifest.source.ends_with("Cooler.Cooler"))
            .unwrap();
        let android = legacy
            .manifests()
            .iter()
            .find(|manifest| manifest.source.ends_with("Android.Android19"))
            .unwrap();

        let cooler_reward = roll_boss_rewards(&catalog, &player, cooler, context(1));
        assert!(
            cooler_reward
                .drops
                .iter()
                .any(|drop| drop.template_id == ItemTemplateId(702))
        );
        assert!((0..10_000).any(|seed| {
            roll_boss_rewards(&catalog, &player, android, context(seed))
                .drops
                .iter()
                .any(|drop| drop.template_id == ItemTemplateId(382))
        }));
    }

    #[test]
    fn bojack_equipment_uses_the_live_shop_options() {
        let catalog = catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let player = player();
        let bujin = legacy
            .manifests()
            .iter()
            .find(|manifest| manifest.source.ends_with("Earth.BUJIN"))
            .unwrap();
        let outcome = roll_boss_rewards(&catalog, &player, bujin, context(7));
        let equipment = outcome
            .drops
            .iter()
            .find(|drop| drop.template_id == ItemTemplateId(423))
            .unwrap();
        assert_eq!(equipment.options, vec![option(50, 13), option(93, 7)]);
    }

    #[test]
    fn paired_event_kills_drop_the_partner_reward() {
        let catalog = catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let player = player();
        let cases = [
            ("HungVuongEvent.SonTinh", 422),
            ("HungVuongEvent.ThuyTinh", 421),
            ("TrungThuEvent.NhatThan", 1276),
            ("TrungThuEvent.NguyetThan", 1277),
        ];

        for (source, expected_item) in cases {
            let manifest = legacy
                .manifests()
                .iter()
                .find(|manifest| manifest.source.ends_with(source))
                .unwrap();
            let outcome = roll_boss_rewards(&catalog, &player, manifest, context(17));
            assert_eq!(outcome.drops.len(), 1);
            assert_eq!(outcome.drops[0].template_id, ItemTemplateId(expected_item));
            assert!(
                outcome.drops[0]
                    .options
                    .iter()
                    .any(|option| { option.option_id == 154 && option.param == 0 })
            );
        }
    }

    #[test]
    fn special_boss_pets_follow_java_prerequisites_and_ranges() {
        let catalog = catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let mut player = player();
        player.gender = Gender::Saiyan;
        let manifest = |suffix: &str| {
            legacy
                .manifests()
                .iter()
                .find(|manifest| manifest.source.ends_with(suffix))
                .copied()
                .unwrap()
        };

        let broly = roll_boss_rewards(&catalog, &player, manifest("Broly.SuperBroly"), context(21))
            .pet_reward
            .unwrap();
        assert_eq!(broly.pet.type_pet, 0);
        assert_eq!(broly.pet.gender, 2);
        assert_eq!(broly.pet.name, "$[Broly]Đệ tử");
        assert!((800..=2_100).contains(&broly.pet.base_hp));
        assert!((800..=2_100).contains(&broly.pet.base_mp));
        assert!((20..=45).contains(&broly.pet.base_damage));
        assert_eq!(broly.pet.equipment_capacity, 6);
        assert_eq!(broly.pet.skills.len(), 4);
        assert!(matches!(broly.pet.skills[0].template_id.0, 0 | 2 | 4));

        let missing_base = roll_boss_rewards(
            &catalog,
            &player,
            manifest("BossGirf.BossGirf"),
            context(22),
        );
        assert!(missing_base.pet_reward.is_none());
        assert!(!missing_base.notices.is_empty());

        player.pet = Some(broly.pet);
        player.pet.as_mut().unwrap().limit_power = 7;
        let beach = roll_boss_rewards(
            &catalog,
            &player,
            manifest("BossGirf.BossGirf"),
            context(23),
        )
        .pet_reward
        .unwrap();
        assert_eq!(beach.pet.type_pet, 9);
        assert_eq!(beach.pet.limit_power, 7);
        assert_eq!(beach.pet.equipment_capacity, 7);
        assert_eq!(beach.pet.skills.len(), 5);
    }

    #[test]
    fn all_super_broly_manifests_grant_broly_disciple_or_notify_when_already_owned() {
        let catalog = GameCatalog::default();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let mut player = player();
        player.gender = Gender::Namek;

        for source in [
            "boss.boss_manifest.Broly.SuperBroly",
            "nro.boss.list.Broly.SuperBroly",
            "nro.boss.list.Broly.SuperBrolyZone0",
            "nro.boss.list.Broly.SuperBrolyNew",
        ] {
            let super_manifest = legacy
                .manifests()
                .iter()
                .find(|manifest| manifest.source == source)
                .copied()
                .expect(source);
            let rewarded = roll_boss_rewards(&catalog, &player, super_manifest, context(21));
            let pet_reward = rewarded.pet_reward.expect(source);
            assert_eq!(pet_reward.pet.type_pet, 0);
            assert_eq!(pet_reward.pet.gender, 1);
            assert_eq!(pet_reward.pet.name, "$[Broly]Đệ tử");

            let mut already_has_pet = player.clone();
            already_has_pet.pet = Some(pet_reward.pet);
            let duplicate =
                roll_boss_rewards(&catalog, &already_has_pet, super_manifest, context(21));
            assert!(duplicate.pet_reward.is_none());
            assert_eq!(duplicate.notices, vec!["Bạn đã có đệ tử rồi".to_owned()]);
        }
    }

    #[test]
    fn admin_pet_starter_pool_includes_combo_and_kaioken_without_changing_other_pets() {
        let player = player();
        for type_pet in [0, 1, 9, 11] {
            let mut seen = std::collections::BTreeSet::new();
            for seed in 0..200 {
                let pet = build_pet(
                    &player,
                    &mut RewardRng::from_seed(seed),
                    type_pet,
                    "$Admin",
                    15_000_000,
                    5_000,
                    5_000,
                    100,
                    10,
                    100,
                    0,
                    7,
                    5,
                );
                assert_eq!(pet.skills[0].point, 1);
                assert!(pet.skills.iter().skip(1).all(|skill| skill.point == 0));
                seen.insert(pet.skills[0].template_id.0);
            }
            assert_eq!(
                seen.into_iter().collect::<Vec<_>>(),
                if type_pet == 11 {
                    vec![0, 2, 4, 9, 17]
                } else {
                    vec![0, 2, 4]
                }
            );
        }
    }

    #[test]
    fn broly_vip_admin_egg_chance_matches_mabu_without_replacing_any_disciple() {
        let catalog = catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let manifest = legacy
            .manifests()
            .iter()
            .find(|manifest| manifest.source.ends_with("BrolyVip.BrolyVip"))
            .copied()
            .unwrap();
        let base = special_pet(
            &player(),
            &mut RewardRng::from_seed(0),
            1,
            "$Mabu",
            60_000_000_000,
            5_000,
            10_000,
            1_000,
            1_500,
            50,
            100,
            100,
            7,
            "",
            "",
        )
        .pet;
        for pet_type in [None, Some(0), Some(1), Some(9), Some(11)] {
            let mut player = player();
            player.pet = pet_type.map(|pet_type| {
                let mut pet = base.clone();
                pet.type_pet = pet_type;
                pet
            });
            for killed_by_pet in [false, true] {
                for rate in [0, 100, 200, 10_000] {
                    let mut eggs = 0;
                    for seed in 0..10_000 {
                        let mut reward_context = context(seed);
                        reward_context.killed_by_pet = killed_by_pet;
                        let outcome = roll_boss_rewards_with_rate(
                            &catalog,
                            &player,
                            manifest,
                            reward_context,
                            rate,
                        );
                        assert!(outcome.pet_reward.is_none());
                        assert!(outcome.notices.is_empty());
                        assert!(outcome.drops.len() <= 1);
                        for drop in outcome.drops {
                            eggs += 1;
                            assert_eq!(drop.template_id, ItemTemplateId(2026));
                            assert_eq!(drop.quantity, 1);
                            assert_eq!(drop.owner, BossDropOwner::Killer);
                            assert!(drop.options.is_empty());
                        }
                    }
                    let expected = match rate {
                        0 => 0..=0,
                        100 => 2_800..=3_200,
                        200 => 5_700..=6_300,
                        10_000 => 10_000..=10_000,
                        _ => unreachable!(),
                    };
                    assert!(
                        expected.contains(&eggs),
                        "pet={pet_type:?}, killed_by_pet={killed_by_pet}, rate={rate}, eggs={eggs}"
                    );
                }
            }
        }
    }

    #[test]
    fn mabu_point_only_rewards_report_the_missing_dungeon_state() {
        let catalog = catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let player = player();
        let cases = [
            ("MajinBuu12H.BuiBui", "+10"),
            ("MajinBuu12H.BuiBui2", "+10"),
            ("MajinBuu12H.Cadic", "+10"),
            ("MajinBuu12H.Drabura", "+10"),
            ("MajinBuu12H.Drabura2", "+10"),
            ("MajinBuu12H.Drabura3", "+20"),
            ("MajinBuu12H.Goku", "+10"),
            ("MajinBuu12H.Yacon", "+10"),
        ];

        for (source, expected_points) in cases {
            let manifest = legacy
                .manifests()
                .iter()
                .find(|manifest| manifest.source.ends_with(source))
                .unwrap();
            let outcome = roll_boss_rewards(&catalog, &player, manifest, context(31));
            assert!(outcome.drops.is_empty());
            assert!(
                outcome
                    .notices
                    .iter()
                    .any(|notice| notice.contains(expected_points) && notice.contains("fightMabu"))
            );
        }
    }
}
