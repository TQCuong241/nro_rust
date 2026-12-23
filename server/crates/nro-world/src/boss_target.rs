use crate::java_random::JavaRandom;
use nro_domain::{PlayerId, Position};
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct ActorIdentity(Arc<()>);

impl PartialEq for ActorIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.matches(other)
    }
}

impl Eq for ActorIdentity {}

impl ActorIdentity {
    fn matches(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BossTargetKey {
    Player(PlayerId),
    Pet(PlayerId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BossTargetCandidate {
    pub(crate) key: BossTargetKey,
    pub(crate) identity: ActorIdentity,
    pub(crate) id: PlayerId,
    pub(crate) position: Position,
    pub(crate) alive: bool,
    pub(crate) invisible: bool,
    pub(crate) holding_mabu: bool,
    pub(crate) held_by_mabu: bool,
    pub(crate) owned_by_boss: bool,
}

pub(crate) fn random_target(
    candidates: &[BossTargetCandidate],
    random: &mut JavaRandom,
) -> Option<BossTargetCandidate> {
    let eligible = candidates
        .iter()
        .filter(|candidate| {
            !candidate.invisible && !candidate.holding_mabu && !candidate.held_by_mabu
        })
        .collect::<Vec<_>>();
    random
        .index(eligible.len())
        .map(|index| eligible[index].clone())
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct BossTargetCache {
    pub(crate) target: Option<BossTargetCandidate>,
    pub(crate) last_target_at_ms: u64,
    pub(crate) timeout_ms: u64,
}

impl BossTargetCache {
    pub(crate) fn select(
        &mut self,
        candidates: Option<&[BossTargetCandidate]>,
        now_ms: u64,
        random: &mut JavaRandom,
    ) -> Option<BossTargetCandidate> {
        let candidates = candidates?;
        self.target = self.target.as_ref().and_then(|cached| {
            candidates
                .iter()
                .find(|candidate| {
                    candidate.key == cached.key
                        && candidate.identity.matches(&cached.identity)
                        && candidate.alive
                })
                .cloned()
        });
        if self.target.is_none() || now_ms.saturating_sub(self.last_target_at_ms) > self.timeout_ms
        {
            self.target = random_target(candidates, random);
            self.last_target_at_ms = now_ms;
            self.timeout_ms = 5_000
                + random
                    .next_int(2_001)
                    .expect("positive target timeout bound") as u64;
        }
        if self
            .target
            .as_ref()
            .is_some_and(|target| target.owned_by_boss)
        {
            self.target = None;
        }
        self.target.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPOCH: u64 = 1_700_000_000_000;

    fn candidate(id: i64, pet: bool) -> BossTargetCandidate {
        BossTargetCandidate {
            key: if pet {
                BossTargetKey::Pet(PlayerId(-id))
            } else {
                BossTargetKey::Player(PlayerId(id))
            },
            identity: ActorIdentity::default(),
            id: PlayerId(id),
            position: Position::default(),
            alive: true,
            invisible: false,
            holding_mabu: false,
            held_by_mabu: false,
            owned_by_boss: false,
        }
    }

    #[test]
    fn actor_identity_equality_preserves_java_reference_not_holder_value() {
        let original = ActorIdentity::default();
        assert_eq!(original, original.clone());
        assert_ne!(original, ActorIdentity::default());
    }

    #[test]
    fn java_reference_ordered_pool_includes_dead_and_ordinary_pets() {
        let mut profile = None;
        let mut random = JavaRandom::new(0);
        let mut candidates = Vec::new();
        let mut checked = 0;
        for row in include_str!("../testdata/boss_target_pool_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let seed = fields[0].parse::<i64>().unwrap();
            let mask = fields[1].parse::<u8>().unwrap();
            if profile != Some((seed, mask)) {
                random = JavaRandom::new(seed);
                candidates = [
                    (30, false),
                    (10, false),
                    (20, false),
                    (-40, true),
                    (-90, true),
                ]
                .map(|(id, pet)| candidate(id, pet))
                .to_vec();
                candidates[0].invisible = mask & 1 != 0;
                candidates[1].holding_mabu = mask & 2 != 0;
                candidates[2].alive = false;
                candidates[2].held_by_mabu = mask & 4 != 0;
                candidates[3].invisible = mask & 8 != 0;
                candidates[4].invisible = mask & 16 != 0;
                candidates[4].owned_by_boss = true;
                profile = Some((seed, mask));
            }
            assert_eq!(fields[3], "1,2,3,4,5,-1", "{row}");
            let target = random_target(&candidates, &mut random);
            let label = target.as_ref().map_or(-1, |target| {
                candidates
                    .iter()
                    .position(|actor| actor.identity.matches(&target.identity))
                    .unwrap() as i32
                    + 1
            });
            assert_eq!(label, fields[4].parse::<i32>().unwrap(), "{row}");
            assert_eq!(
                target.as_ref().map_or(0, |target| target.id.0),
                fields[5].parse::<i64>().unwrap(),
                "{row}"
            );
            assert_eq!(
                target.is_some_and(|target| !target.alive),
                fields[6].parse::<bool>().unwrap(),
                "{row}"
            );
            assert_eq!(random.draws, fields[7].parse::<u64>().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 1_152);
    }

    #[test]
    fn java_reference_cache_strict_timeout_identity_zone_and_post_pick_own_pet() {
        let mut profile = None;
        let mut random = JavaRandom::new(0);
        let mut actors: Vec<(i32, BossTargetCandidate)> = Vec::new();
        let mut order: Vec<usize> = Vec::new();
        let mut cache = BossTargetCache::default();
        let mut original = 0;
        let mut displaced = None;
        let mut now_ms = EPOCH;
        let mut checked = 0;
        for row in include_str!("../testdata/boss_target_cache_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let seed = fields[0].parse::<i64>().unwrap();
            let case = fields[1].parse::<usize>().unwrap();
            let phase = fields[2].parse::<usize>().unwrap();
            if profile != Some((seed, case)) {
                random = JavaRandom::new(seed);
                cache = BossTargetCache::default();
                let pet = matches!(case, 3 | 4);
                let mut target = candidate(if pet { -30 } else { 30 }, pet);
                target.invisible = case == 1;
                target.alive = case != 2;
                target.owned_by_boss = case == 3;
                target.holding_mabu = case == 6;
                target.held_by_mabu = case == 7;
                actors = vec![(1, target)];
                order = if case == 9 { Vec::new() } else { vec![0] };
                if case == 0 {
                    actors.push((2, candidate(10, false)));
                    actors.push((3, candidate(-40, true)));
                    order.extend([1, 2]);
                }
                original = 0;
                displaced = None;
                now_ms = EPOCH;
                profile = Some((seed, case));
            }
            let cached_index = cache.target.as_ref().and_then(|target| {
                actors
                    .iter()
                    .position(|(_, actor)| actor.identity.matches(&target.identity))
            });
            if phase == 1
                && let Some(index) = cached_index
            {
                actors[index].1.invisible = case != 5;
                actors[index].1.holding_mabu = true;
                actors[index].1.held_by_mabu = true;
            }
            if phase == 2 || phase == 12 {
                now_ms = cache.last_target_at_ms + cache.timeout_ms;
            } else if phase == 3 || phase == 13 {
                now_ms = cache.last_target_at_ms + cache.timeout_ms + 1;
            } else if phase != 0 {
                now_ms += 1;
            }
            if phase == 4
                && let Some(index) = cached_index
            {
                actors[index].1.alive = false;
            }
            if phase == 7 {
                actors[original].1.alive = true;
                actors[original].1.invisible = false;
                actors[original].1.holding_mabu = false;
                actors[original].1.held_by_mabu = false;
            }
            if phase == 8
                && let Some(index) = cached_index
            {
                order.retain(|entry| *entry != index);
                displaced = Some(index);
            }
            if phase == 9
                && let Some(index) = displaced
            {
                order.push(index);
            }
            if phase == 10
                && let Some(index) = cached_index
            {
                order.retain(|entry| *entry != index);
                order.push(index);
            }
            if phase == 11
                && let Some(index) = cached_index
            {
                order.retain(|entry| *entry != index);
                actors.push((11, candidate(actors[index].1.id.0, false)));
                order.push(actors.len() - 1);
            }
            let candidates = order
                .iter()
                .map(|index| actors[*index].1.clone())
                .collect::<Vec<_>>();
            let returned = cache.select(
                (phase != 5).then_some(candidates.as_slice()),
                now_ms,
                &mut random,
            );
            let label = |target: Option<&BossTargetCandidate>| {
                target.map_or(-1, |target| {
                    actors
                        .iter()
                        .find(|(_, actor)| actor.identity.matches(&target.identity))
                        .unwrap()
                        .0
                })
            };
            let roster = order
                .iter()
                .map(|index| actors[*index].0.to_string())
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(now_ms - EPOCH, fields[3].parse::<u64>().unwrap(), "{row}");
            assert_eq!(roster, fields[4], "{row}");
            assert_eq!(
                label(returned.as_ref()),
                fields[5].parse::<i32>().unwrap(),
                "{row}"
            );
            assert_eq!(
                returned.as_ref().map_or(0, |target| target.id.0),
                fields[6].parse::<i64>().unwrap(),
                "{row}"
            );
            assert_eq!(
                returned.as_ref().is_some_and(|target| !target.alive),
                fields[7].parse::<bool>().unwrap(),
                "{row}"
            );
            assert_eq!(
                label(cache.target.as_ref()),
                fields[8].parse::<i32>().unwrap(),
                "{row}"
            );
            assert_eq!(
                cache.last_target_at_ms as i64 - EPOCH as i64,
                fields[9].parse::<i64>().unwrap(),
                "{row}"
            );
            assert_eq!(
                cache.timeout_ms,
                fields[10].parse::<u64>().unwrap(),
                "{row}"
            );
            assert_eq!(random.draws, fields[11].parse::<u64>().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 840);
    }
}
