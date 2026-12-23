use crate::{WorldEvent, WorldPet, WorldUpdate, Zone, ZoneKey};
use nro_domain::{ItemStack, PlayerId, van_hon_phien};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PetEquipmentEffects {
    pub hp_leech_percent: i64,
    pub mp_leech_percent: i64,
    pub mob_hp_leech_percent: i64,
    pub critical_damage_percent: i64,
    pub mob_damage_percent: i64,
    pub boss_damage_percent: i64,
    pub flag_bag: Option<i16>,
    pub mount_id: Option<i16>,
}

impl PetEquipmentEffects {
    #[must_use]
    pub fn from_equipment(equipment: &[ItemStack]) -> Self {
        let banner = van_hon_phien::bonuses(equipment);
        let mut effects = Self {
            hp_leech_percent: banner.leech_percent,
            mp_leech_percent: banner.leech_percent,
            critical_damage_percent: banner.critical_damage_percent,
            ..Self::default()
        };
        for option in equipment.iter().flat_map(|item| &item.options) {
            let value = i64::from(option.param.max(0));
            let target = match option.option_id {
                95 => &mut effects.hp_leech_percent,
                96 => &mut effects.mp_leech_percent,
                104 => &mut effects.mob_hp_leech_percent,
                5 => &mut effects.critical_damage_percent,
                19 => &mut effects.mob_damage_percent,
                204 => &mut effects.boss_damage_percent,
                _ => continue,
            };
            *target = target.saturating_add(value);
        }
        effects
    }

    pub(crate) fn attack_damage(self, damage: i64, critical: bool, target_bonus: i64) -> i64 {
        let damage = if critical {
            damage.saturating_add(percent_of(damage, self.critical_damage_percent))
        } else {
            damage
        };
        damage.saturating_add(percent_of(damage, target_bonus))
    }
}

fn percent_of(value: i64, percent: i64) -> i64 {
    (i128::from(value.max(0)) * i128::from(percent.max(0)) / 100).min(i128::from(i64::MAX)) as i64
}

impl WorldPet {
    pub(crate) fn recover_attack_vitals(&mut self, damage: i64, mob: bool) -> bool {
        if damage <= 0 || !self.combat.alive() {
            return false;
        }
        let effects = self.equipment_effects;
        let hp_recovery = percent_of(damage, effects.hp_leech_percent).saturating_add(if mob {
            percent_of(damage, effects.mob_hp_leech_percent)
        } else {
            0
        });
        let hp = self
            .combat
            .hp
            .saturating_add(hp_recovery)
            .min(self.combat.max_hp);
        let mp = self
            .combat
            .mp
            .saturating_add(percent_of(damage, effects.mp_leech_percent))
            .min(self.combat.max_mp);
        if hp == self.combat.hp && mp == self.combat.mp {
            return false;
        }
        self.combat.hp = hp;
        self.combat.mp = mp;
        self.combat_version = self.combat_version.wrapping_add(1);
        true
    }

    pub(crate) fn attack_recovery_update(
        &self,
        zone: ZoneKey,
        recipients: Vec<PlayerId>,
    ) -> WorldUpdate {
        WorldUpdate {
            recipients,
            event: WorldEvent::PetPointsRecovered {
                master_id: self.master_id,
                pet_id: self.id,
                zone,
                actor: self.actor_context(zone),
                session_id: self.owner_session_id,
                hp: self.combat.hp,
                mp: self.combat.mp,
                max_hp: self.combat.max_hp,
                status: self.status,
                combat_version: self.combat_version,
            },
        }
    }
}

impl Zone {
    pub(crate) fn recover_pet_attack_vitals(
        &mut self,
        master_id: PlayerId,
        damage: i64,
        mob: bool,
    ) -> Vec<WorldUpdate> {
        let recipients = self.recipients();
        let Some(pet) = self.pets.get_mut(&master_id) else {
            return Vec::new();
        };
        if !pet.recover_attack_vitals(damage, mob) {
            return Vec::new();
        }
        vec![pet.attack_recovery_update(self.key, recipients)]
    }
}
