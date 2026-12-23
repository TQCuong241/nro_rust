use crate::boss_target::BossTargetCandidate;
use crate::{JavaRandom, WorldBoss, java_boss_skill_attack_range, java_boss_within_attack_range};
use nro_domain::{Position, SkillTemplateId};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BossAttackPlan {
    pub(crate) target: BossTargetCandidate,
    pub(crate) skill_index: usize,
    pub(crate) within_range: bool,
    pub(crate) movement: Option<Position>,
}

impl WorldBoss {
    pub(crate) fn prepare_base_attack(
        &mut self,
        candidates: Option<&[BossTargetCandidate]>,
        now_ms: u64,
        random: &mut JavaRandom,
    ) -> Option<BossAttackPlan> {
        if !self.try_skill_selection_attempt(now_ms) {
            return None;
        }
        let target = self.target_cache.select(candidates, now_ms, random)?;
        if !target.alive {
            return None;
        }
        let skill_index = self.select_defined_skill(self.phase().skills.len(), random)?;
        let template_id = self.phase().skills[skill_index].template_id;
        let range = java_boss_skill_attack_range(template_id);
        let within_range = java_boss_within_attack_range(self.position, target.position, range);
        let movement = attack_movement(
            self.position,
            target.position,
            template_id,
            within_range,
            random,
        );
        if let Some(position) = movement {
            self.position = position;
            self.last_move_at_ms = now_ms;
        }
        Some(BossAttackPlan {
            target,
            skill_index,
            within_range,
            movement,
        })
    }
}

fn attack_movement(
    current: Position,
    target: Position,
    template_id: SkillTemplateId,
    within_range: bool,
    random: &mut JavaRandom,
) -> Option<Position> {
    let request = if within_range {
        if !random.is_true(5, 20) {
            return None;
        }
        let ranged = matches!(template_id.0, 1 | 3 | 5);
        let direction = random.get_one(-1, 1);
        let offset = if ranged {
            20 + random.next_int(181).expect("positive ranged offset bound")
        } else {
            10 + random.next_int(31).expect("positive melee offset bound")
        };
        let request_x = i32::from(target.x) + direction * offset;
        let request_y = if random.next_int(10).expect("positive height choice bound") % 2 == 0 {
            i32::from(target.y)
        } else {
            i32::from(target.y)
                - random
                    .next_int(if ranged { 71 } else { 51 })
                    .expect("positive height offset bound")
        };
        (request_x, request_y)
    } else {
        if !random.is_true(1, 2) {
            return None;
        }
        (i32::from(target.x), i32::from(target.y))
    };
    let direction = if i32::from(current.x) - request.0 < 0 {
        1
    } else {
        -1
    };
    let step = 40 + random.next_int(21).expect("positive move step bound");
    let height = request.1 - if random.is_true(3, 10) { 50 } else { 0 };
    Some(Position {
        x: (i32::from(current.x) + direction * step) as i16,
        y: height as i16,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boss_target::{ActorIdentity, BossTargetKey};
    use crate::{
        PK_ALL, PK_NON, WorldBossAppearType, WorldBossDefinition, WorldBossPhase, WorldBossSkill,
        ZoneKey,
    };
    use nro_domain::{MapId, PlayerId, ZoneId};

    const EPOCH: u64 = 1_700_000_000_000;

    fn reference_boss(slots: usize) -> WorldBoss {
        let templates = [0, 1, 3, 4, 17];
        let definition = WorldBossDefinition {
            id: -9_000,
            canonical_id: None,
            notify_disabled: true,
            zone_01_spawn_disabled: false,
            phases: vec![WorldBossPhase {
                name: "movement reference".to_owned(),
                gender: 0,
                head: 1,
                body: 2,
                leg: 3,
                flag_bag: -1,
                aura: -1,
                effect_front: -1,
                flag: 0,
                attack: 10,
                max_hp: 1_000,
                max_mp: 100,
                defense: 0,
                map_id: MapId(0),
                candidate_map_ids: vec![MapId(0)],
                respawn_delay_ms: 60_000,
                lifetime_ms: None,
                skill_id: 4,
                attack_cooldown_ms: 0,
                skills: (0..slots)
                    .map(|index| WorldBossSkill {
                        skill_id: 100 + index as i16 / 2,
                        template_id: SkillTemplateId(templates[index % templates.len()]),
                        point: 1,
                        mana_use: 0,
                        mana_use_type: 0,
                        cooldown_ms: match index {
                            0 => 2_000,
                            1 => 1_000,
                            _ => 0,
                        },
                        weight: 0,
                        damage_percent: 100,
                    })
                    .collect(),
                start_chat: Vec::new(),
                middle_chat: Vec::new(),
                end_chat: Vec::new(),
                appear_type: WorldBossAppearType::Default,
                companion_ids: Vec::new(),
            }],
        };
        let mut boss = WorldBoss::from_definition(
            definition,
            0,
            ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            },
            Position::default(),
            EPOCH,
        )
        .unwrap();
        boss.last_attack_at_ms = EPOCH;
        boss.last_skill_selection_at_ms = Some(EPOCH);
        boss
    }

    fn reference_roster() -> Vec<(i32, BossTargetCandidate)> {
        [
            (30, false),
            (10, false),
            (20, false),
            (-40, true),
            (-90, true),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (id, pet))| {
            let label = index as i32 + 1;
            (
                label,
                BossTargetCandidate {
                    key: if pet {
                        BossTargetKey::Pet(PlayerId(-id))
                    } else {
                        BossTargetKey::Player(PlayerId(id))
                    },
                    identity: ActorIdentity::default(),
                    id: PlayerId(id),
                    position: Position {
                        x: label as i16 * 20,
                        y: 0,
                    },
                    alive: label != 3,
                    invisible: false,
                    holding_mabu: false,
                    held_by_mabu: false,
                    owned_by_boss: label == 5,
                },
            )
        })
        .collect()
    }

    #[test]
    fn java_reference_coupled_target_slot_movement_attempt_and_cooldown_trace() {
        let mut profile = None;
        let mut boss = reference_boss(1);
        let mut random = JavaRandom::new(0);
        let mut actors = reference_roster();
        let mut order = Vec::new();
        let mut calls = 0_u64;
        let mut checks = 0_u64;
        let mut moves = 0_u64;
        let mut checked = 0;
        let mut cooling_moves = 0;
        let mut out_of_range_moves = 0;
        let mut non_pk_frames = 0;
        for row in include_str!("../testdata/boss_target_attack_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let seed = fields[0].parse::<i64>().unwrap();
            let slots = fields[1].parse::<usize>().unwrap();
            let case = fields[2].parse::<u8>().unwrap();
            let phase = fields[3].parse::<u8>().unwrap();
            let relative_time = fields[4].parse::<u64>().unwrap();
            if profile != Some((seed, slots, case)) {
                boss = reference_boss(slots);
                random = JavaRandom::new(seed);
                actors = reference_roster();
                order = (0..actors.len()).collect::<Vec<_>>();
                calls = 0;
                checks = 0;
                moves = 0;
                profile = Some((seed, slots, case));
            }
            let cached_index =
                boss.target_cache.target.as_ref().and_then(|target| {
                    actors.iter().position(|(_, actor)| actor.key == target.key)
                });
            if case == 1 {
                if phase == 4
                    && let Some(index) = cached_index
                    && index != 1
                {
                    actors[index].1.invisible = true;
                }
                if phase == 7
                    && let Some(index) = cached_index
                {
                    actors[index].1.alive = false;
                }
                if phase == 10 {
                    order.clear();
                }
                if phase == 13 {
                    order = (0..actors.len()).collect();
                }
                if phase == 15 {
                    for (_, actor) in &mut actors {
                        actor.alive = true;
                        actor.invisible = false;
                        actor.holding_mabu = false;
                        actor.held_by_mabu = false;
                    }
                }
            }
            if phase == 17 {
                boss.pk_type = PK_NON;
                non_pk_frames += 1;
            }
            if phase == 18 {
                boss.pk_type = PK_ALL;
            }
            let candidates = order
                .iter()
                .map(|index| actors[*index].1.clone())
                .collect::<Vec<_>>();
            let now_ms = EPOCH + relative_time;
            let plan = boss.prepare_base_attack(Some(&candidates), now_ms, &mut random);
            let mut cast_target = -1;
            let mut accepted = false;
            if let Some(plan) = plan {
                if plan.movement.is_some() {
                    moves += 1;
                }
                if plan.within_range {
                    calls += 1;
                    cast_target = actors
                        .iter()
                        .find(|(_, actor)| actor.key == plan.target.key)
                        .unwrap()
                        .0;
                    let cooldown = boss.phase().skills[plan.skill_index].cooldown_ms;
                    accepted = !boss.skill_is_cooling(plan.skill_index, cooldown, now_ms);
                    if accepted {
                        boss.record_selected_skill_use(now_ms);
                        boss.attack_count += 1;
                    } else if plan.movement.is_some() {
                        cooling_moves += 1;
                    }
                    checks += 1;
                } else if plan.movement.is_some() {
                    out_of_range_moves += 1;
                }
            }
            let cached = boss.target_cache.target.as_ref().map_or(-1, |target| {
                actors
                    .iter()
                    .find(|(_, actor)| actor.key == target.key)
                    .unwrap()
                    .0
            });
            let roster = order
                .iter()
                .map(|index| actors[*index].0.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let actual = [
                boss.pk_type.to_string(),
                roster,
                cached.to_string(),
                (boss.target_cache.last_target_at_ms as i64 - EPOCH as i64).to_string(),
                boss.target_cache.timeout_ms.to_string(),
                (boss.last_attack_at_ms - EPOCH).to_string(),
                boss.selected_skill_index
                    .map_or(-1, |index| index as i64)
                    .to_string(),
                boss.selected_skill_id.map_or(-1, i64::from).to_string(),
                boss.attack_count.to_string(),
                calls.to_string(),
                cast_target.to_string(),
                accepted.to_string(),
                boss.position.x.to_string(),
                boss.position.y.to_string(),
                moves.to_string(),
                checks.to_string(),
                random.draws.to_string(),
            ];
            assert_eq!(actual.join("\t"), fields[5..].join("\t"), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 864);
        assert!(cooling_moves > 0);
        assert!(out_of_range_moves > 0);
        assert_eq!(non_pk_frames, 36);
    }
}
