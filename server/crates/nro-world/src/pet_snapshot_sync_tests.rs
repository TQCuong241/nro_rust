use crate::{PetStatus, WorldPet, WorldPetSync};
use nro_domain::{ActivationSetBonuses, CombatStats, MapId, PlayerId, Position};

#[test]
fn pet_snapshot_sync_keeps_explicit_dead_mana_and_pk_separate_from_actual_death_effects() {
    for supplied_mp in [0, 30] {
        let mut pet = WorldPet::new(
            PlayerId(101),
            MapId(21),
            Position { x: 540, y: 300 },
            PetStatus::Protect,
            WorldPetSync {
                aura: -1,
                combat: CombatStats {
                    hp: 337,
                    max_hp: 337,
                    mp: 137,
                    max_mp: 779,
                    attack: 43,
                    defense: 3,
                    critical_percent: 2,
                },
                name: "phase-disciple".to_owned(),
                gender: 0,
                head: 1,
                body: 2,
                leg: 3,
                level: 7,
                skills: Vec::new(),
                selected_skill: None,
                disciple_charm_active: false,
                wearing_invisibility: false,
                activation_sets: ActivationSetBonuses::default(),
            },
        )
        .unwrap();
        pet.targeting.pk_type = 3;
        let mut snapshot = pet.sync_state();
        snapshot.combat.hp = 0;
        snapshot.combat.mp = supplied_mp;
        pet.sync_from(snapshot, 250_000).unwrap();
        assert_eq!(
            (pet.combat.hp, pet.combat.mp, pet.targeting.pk_type),
            (0, supplied_mp, 3)
        );
        assert_eq!(pet.last_die_at_ms, 250_000);
        let mut snapshot = pet.sync_state();
        snapshot.combat.mp = 70;
        pet.sync_from(snapshot, 250_999).unwrap();
        assert_eq!(
            (pet.combat.hp, pet.combat.mp, pet.targeting.pk_type),
            (0, 70, 3)
        );
        assert_eq!(pet.last_die_at_ms, 250_000);
        pet.record_death(251_000);
        assert_eq!(
            (pet.combat.hp, pet.combat.mp, pet.targeting.pk_type),
            (0, 0, 0)
        );
        assert_eq!(pet.last_die_at_ms, 251_000);
    }
}
