use super::{
    ActivationSetKind, DerivedPlayerStats, ItemStack, ItemTemplateId, PetSnapshot, PlayerSnapshot,
    activation_set_counts, derive_equipment_stats_for_point,
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PointCalculationState {
    clan_bonuses: super::ClanBonuses,
    clothes: Option<[u8; 20]>,
    calculated: Option<DerivedPlayerStats>,
    fusion_vitals: Option<[i64; 2]>,
    recovery: Option<PointRecoveryRates>,
    recovery_options: PointRecoveryOptions,
    speed: Option<u8>,
    previous_mp_max: i64,
    seal_flags: [bool; 3],
    gogeta: bool,
    wearing_train_armor: bool,
    train_armor: Option<ItemStack>,
    train_armor_templates: Vec<ItemTemplateId>,
    worldcup: u8,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FusionPointBonuses {
    pub hp: i32,
    pub mp: i32,
    pub damage: i32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PointRecoveryRates {
    pub hp: i64,
    pub mp: i64,
}

impl PointRecoveryRates {
    #[must_use]
    pub fn recover_vitals(self, hp: i64, mp: i64, max_hp: i64, max_mp: i64) -> (i64, i64) {
        if hp <= 0 {
            return (hp, mp);
        }
        let hp_amount = self.hp;
        let mp_amount = self.mp;
        let hp = if hp_amount > 0 {
            hp.saturating_add(hp_amount).min(max_hp)
        } else {
            hp
        };
        let mp = mp.saturating_add(mp_amount).clamp(0, max_mp);
        (hp, mp)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct PointRecoveryOptions {
    hp_flat: i32,
    mp_flat: i32,
    hp_percent: i16,
    mp_percent: i16,
    team_percent: i16,
}

fn derive_recovery_options<'items>(
    previous: PointRecoveryOptions,
    options: impl Iterator<Item = &'items crate::ItemOption>,
) -> PointRecoveryOptions {
    let mut hp_flat = previous.hp_flat;
    let mut mp_flat = previous.mp_flat;
    let mut hp_percent = 0_i16;
    let mut mp_percent = 0_i16;
    let mut team_percent = 0_i16;
    for option in options {
        match option.option_id {
            27 => hp_flat = hp_flat.wrapping_add(option.param),
            28 => mp_flat = mp_flat.wrapping_add(option.param),
            80 => hp_percent = hp_percent.wrapping_add(option.param as i16),
            81 => mp_percent = mp_percent.wrapping_add(option.param as i16),
            173 => team_percent = team_percent.wrapping_add(option.param as i16),
            _ => {}
        }
    }
    PointRecoveryOptions {
        hp_flat,
        mp_flat,
        hp_percent,
        mp_percent,
        team_percent,
    }
}

impl PointRecoveryOptions {
    fn rates(self, stats: DerivedPlayerStats) -> PointRecoveryRates {
        let hp_percent = i64::from(self.hp_percent.clamp(0, 100));
        let mp_percent = i64::from(self.mp_percent.clamp(0, 100));
        let team_percent = i64::from(self.team_percent.clamp(0, 100));
        PointRecoveryRates {
            hp: (stats.max_hp / 100)
                .saturating_add(i64::from(self.hp_flat))
                .saturating_add(super::multiply_percent(stats.max_hp, hp_percent))
                .saturating_add(super::multiply_percent(stats.max_hp, team_percent)),
            mp: (stats.max_mp / 100)
                .saturating_add(i64::from(self.mp_flat))
                .saturating_add(super::multiply_percent(stats.max_mp, mp_percent))
                .saturating_add(super::multiply_percent(stats.max_mp, team_percent)),
        }
    }
}

pub(super) fn porata2_item(inventory: &[ItemStack]) -> Option<&ItemStack> {
    inventory
        .iter()
        .filter(|item| item.template_id.0 == 921)
        .min_by_key(|item| item.slot)
}

impl PointCalculationState {
    pub(super) fn clan_bonuses(&self) -> super::ClanBonuses {
        self.clan_bonuses
    }

    pub(super) fn set_clan_bonuses(&mut self, bonuses: super::ClanBonuses) {
        self.clan_bonuses = bonuses;
    }

    pub(super) fn calculated_stats(&self) -> Option<DerivedPlayerStats> {
        self.calculated
    }

    pub(super) fn calculated_fusion_vitals(&self) -> Option<[i64; 2]> {
        self.fusion_vitals
    }

    pub(super) fn calculated_speed(&self) -> Option<u8> {
        self.speed
    }

    pub(super) fn recovery_rates(&self) -> PointRecoveryRates {
        self.recovery.unwrap_or_default()
    }

    pub(super) fn refresh_recovery_rates(&mut self, stats: DerivedPlayerStats) {
        self.recovery = Some(self.recovery_options.rates(stats));
    }

    pub(super) fn clothes_counts(&self) -> [u8; 20] {
        self.clothes.unwrap_or_default()
    }

    pub(super) fn setup_clothes(&mut self, equipment: &[ItemStack]) {
        self.clothes = Some(activation_set_counts(equipment));
        self.worldcup = 0;
    }

    pub(super) fn bind_train_armor_templates(&mut self, templates: Vec<ItemTemplateId>) {
        self.train_armor_templates = templates;
    }

    pub(super) fn set_previous_mp_max(&mut self, maximum: i64) {
        self.previous_mp_max = maximum;
    }

    pub(super) fn set_gogeta(&mut self, active: bool) {
        self.gogeta = active;
    }

    pub(super) fn calculate(
        &mut self,
        base: PointBase,
        equipment: &[ItemStack],
        inventory: &[ItemStack],
        capacity: usize,
        is_player: bool,
        radar_options: &[crate::ItemOption],
    ) {
        self.worldcup = equipment
            .iter()
            .filter(|item| matches!(item.template_id.0, 966 | 982 | 983 | 883 | 904))
            .fold(0_u8, |count, _| count.wrapping_add(1));
        let mut effects = PointEffects {
            is_player,
            counts: self.clothes.unwrap_or_default(),
            previous_mp_max: self.previous_mp_max,
            seal_flags: self.seal_flags,
            gogeta: self.gogeta,
            train_attack_percent: 0,
            train_attack_reduction: 0,
            worldcup: self.worldcup == 2,
        };
        if is_player && capacity >= 7 {
            if let Some(armor) = equipment.iter().find(|item| item.slot == 6) {
                self.wearing_train_armor = true;
                self.train_armor = Some(armor.clone());
                effects.train_attack_reduction = train_armor_percent(armor);
            } else {
                if self.train_armor.is_none() {
                    self.train_armor = inventory
                        .iter()
                        .filter(|item| {
                            self.train_armor_templates
                                .binary_search(&item.template_id)
                                .is_ok()
                        })
                        .filter(|item| {
                            item.options
                                .iter()
                                .any(|option| option.option_id == 9 && option.param > 0)
                        })
                        .min_by_key(|item| item.slot)
                        .cloned();
                }
                if let Some(armor) = &self.train_armor {
                    self.wearing_train_armor = false;
                    if armor
                        .options
                        .iter()
                        .any(|option| option.option_id == 9 && option.param > 0)
                    {
                        effects.train_attack_percent = i64::from(
                            crate::training_armor::training_armor_bonus_percent(armor.template_id),
                        );
                    }
                }
            }
        }
        let porata2 = if is_player && base.porata2_active {
            porata2_item(inventory)
        } else {
            None
        };
        let stats =
            derive_equipment_stats_for_point(base, equipment, effects, porata2, radar_options);
        self.previous_mp_max = stats.max_mp;
        self.calculated = Some(stats);
        self.fusion_vitals = Some(base.fusion_vitals);
        self.recovery_options = derive_recovery_options(
            self.recovery_options,
            porata2
                .into_iter()
                .chain(equipment.iter())
                .flat_map(|item| &item.options)
                .chain(radar_options),
        );
        self.refresh_recovery_rates(stats);
        self.speed = Some(super::items_movement_speed(
            porata2.into_iter().chain(equipment.iter()),
        ));
        let mut seals = [0_i16; 3];
        for option in porata2
            .into_iter()
            .chain(equipment.iter())
            .flat_map(|item| &item.options)
        {
            let index = match option.option_id {
                34 => 0,
                36 => 1,
                35 => 2,
                _ => continue,
            };
            seals[index] = seals[index].wrapping_add(1);
        }
        self.seal_flags = seals.map(|count| count >= 5);
    }

    #[must_use]
    pub fn clothes_observation(&self) -> [u8; 16] {
        let counts = self.clothes.unwrap_or_default();
        [
            counts[ActivationSetKind::Songoku as usize],
            counts[ActivationSetKind::TienShinhan as usize],
            counts[ActivationSetKind::Kirin as usize],
            counts[ActivationSetKind::OcTieu as usize],
            counts[ActivationSetKind::PikkoroDaimao as usize],
            counts[ActivationSetKind::Picolo as usize],
            counts[ActivationSetKind::Kakarot as usize],
            counts[ActivationSetKind::Cadic as usize],
            counts[ActivationSetKind::Nappa as usize],
            counts[ActivationSetKind::Kaioken as usize],
            counts[ActivationSetKind::Slug as usize],
            counts[ActivationSetKind::DamageReduction as usize],
            counts[ActivationSetKind::Nail as usize],
            counts[ActivationSetKind::CadicM as usize],
            counts[ActivationSetKind::UniverseKaio as usize],
            self.worldcup,
        ]
    }

    #[must_use]
    pub const fn point_flags(&self) -> [bool; 5] {
        [
            self.seal_flags[0],
            self.seal_flags[1],
            self.seal_flags[2],
            self.gogeta,
            self.wearing_train_armor,
        ]
    }

    #[must_use]
    pub fn train_armor_template(&self) -> Option<ItemTemplateId> {
        self.train_armor.as_ref().map(|armor| armor.template_id)
    }

    pub fn observe_training_armor_item_change(
        &mut self,
        previous: &ItemStack,
        changed: &ItemStack,
    ) {
        if self.matches_active_training_armor(previous) {
            self.train_armor = Some(changed.clone());
        }
    }

    pub(super) fn matches_active_training_armor(&self, item: &ItemStack) -> bool {
        !self.wearing_train_armor
            && self.train_armor.as_ref().is_some_and(|armor| {
                armor.template_id == item.template_id
                    && armor.quantity == item.quantity
                    && armor.options == item.options
                    && armor.created_at_ms == item.created_at_ms
            })
    }
}

fn train_armor_percent(armor: &ItemStack) -> i16 {
    crate::training_armor::training_armor_percent(armor.template_id)
}

#[derive(Clone, Copy)]
pub(super) struct PointBase {
    pub health: i64,
    pub energy: i64,
    pub damage: i64,
    pub defense: i64,
    pub critical: i32,
    pub pet_fusion_percent: i64,
    pub pet_fusion_mp_from_previous: bool,
    pub fusion_additions: [i64; 3],
    pub fusion_vitals: [i64; 2],
    pub fused_damage: i64,
    pub porata2_active: bool,
}

impl PointBase {
    pub fn player(player: &PlayerSnapshot, now_ms: u64) -> Self {
        let fused_stats = player
            .pet
            .as_ref()
            .filter(|pet| pet.fusion_type != 0)
            .and_then(|_| player.pet_derived_stats_at(now_ms));
        let fusion_additions = fused_stats
            .filter(|_| player.pet.as_ref().is_some_and(|pet| pet.type_pet >= 5))
            .map_or([0; 3], |stats| {
                [
                    super::multiply_percent(stats.max_hp, i64::from(player.fusion_points.hp)),
                    super::multiply_percent(stats.max_mp, i64::from(player.fusion_points.mp)),
                    super::multiply_percent(stats.attack, i64::from(player.fusion_points.damage)),
                ]
            });
        Self {
            health: player.base_hp,
            energy: player.base_mp,
            damage: player.base_damage,
            defense: player.base_defense,
            critical: player.base_critical,
            pet_fusion_percent: 0,
            pet_fusion_mp_from_previous: false,
            fusion_additions,
            fusion_vitals: fused_stats.map_or([0; 2], |stats| [stats.max_hp, stats.max_mp]),
            fused_damage: fused_stats.map_or(0, |stats| stats.attack),
            porata2_active: player.pet.as_ref().is_some_and(|pet| pet.fusion_type == 8),
        }
    }

    pub fn pet(pet: &PetSnapshot) -> Self {
        let (pet_fusion_percent, pet_fusion_mp_from_previous) = if matches!(pet.fusion_type, 6 | 8)
        {
            match pet.type_pet {
                1 => (10, true),
                2 => (20, true),
                3 => (15, true),
                4 => (25, true),
                5 => (20, false),
                6 => (25, false),
                7 => (30, false),
                8 => (35, false),
                9 => (40, false),
                10 => (50, false),
                11 | 12 => (100, false),
                _ => (0, false),
            }
        } else {
            (0, false)
        };
        Self {
            health: pet.base_hp,
            energy: pet.base_mp,
            damage: pet.base_damage,
            defense: pet.base_defense,
            critical: pet.base_critical,
            pet_fusion_percent,
            pet_fusion_mp_from_previous,
            fusion_additions: [0; 3],
            fusion_vitals: [0; 2],
            fused_damage: 0,
            porata2_active: false,
        }
    }
}

pub(super) struct PointEffects {
    pub is_player: bool,
    pub counts: [u8; 20],
    pub previous_mp_max: i64,
    pub seal_flags: [bool; 3],
    pub gogeta: bool,
    pub train_attack_percent: i64,
    pub train_attack_reduction: i16,
    pub worldcup: bool,
}

impl PointEffects {
    pub fn initial(equipment: &[ItemStack], is_player: bool) -> Self {
        Self {
            is_player,
            counts: activation_set_counts(equipment),
            previous_mp_max: 0,
            seal_flags: [false; 3],
            gogeta: false,
            train_attack_percent: 0,
            train_attack_reduction: 0,
            worldcup: false,
        }
    }
}
