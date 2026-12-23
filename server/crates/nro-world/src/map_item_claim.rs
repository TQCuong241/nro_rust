use crate::{MapItem, World, WorldError, WorldEvent, WorldResponse, WorldUpdate, ZoneKey};
use nro_domain::PlayerId;
use std::sync::{Arc, Mutex, TryLockError};

#[derive(Clone, Debug)]
pub struct MapItemClaim(Arc<Mutex<ClaimState>>);

impl PartialEq for MapItemClaim {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for MapItemClaim {}

#[derive(Clone, Debug)]
enum ClaimState {
    Pending,
    Claimed(MapItem),
    Delivered,
    Cancelled,
}

impl Default for MapItemClaim {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(ClaimState::Pending)))
    }
}

impl MapItemClaim {
    pub fn deliver<Value, Error>(
        &self,
        operation: impl FnOnce(&MapItem) -> Result<Value, Error>,
    ) -> Option<Result<Value, Error>> {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let ClaimState::Claimed(item) = &*state else {
            return None;
        };
        let result = operation(item);
        *state = if result.is_ok() {
            ClaimState::Delivered
        } else {
            ClaimState::Cancelled
        };
        Some(result)
    }

    pub fn cancel(&self) {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if !matches!(*state, ClaimState::Delivered) {
            *state = ClaimState::Cancelled;
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PendingMapItemClaim {
    claim: MapItemClaim,
    player_id: PlayerId,
    zone: ZoneKey,
    item: MapItem,
    removed: bool,
}

impl PendingMapItemClaim {
    pub(crate) fn matches(&self, zone: ZoneKey, item_id: i16) -> bool {
        self.zone == zone && self.item.id as i16 == item_id
    }
}

impl World {
    pub(crate) fn clear_map_item_claims(&mut self, key: ZoneKey) -> Vec<i32> {
        let mut cleared = Vec::new();
        for pending in &mut self.map_item_claims {
            if pending.zone == key {
                if let Ok(mut state) = pending.claim.0.try_lock()
                    && !matches!(*state, ClaimState::Delivered)
                {
                    *state = ClaimState::Cancelled;
                }
                if pending.removed {
                    cleared.push(pending.item.id);
                }
                pending.removed = false;
            }
        }
        cleared
    }

    pub(crate) fn claim_map_item(
        &mut self,
        player_id: PlayerId,
        expected_zone: ZoneKey,
        expected: &MapItem,
        claim: MapItemClaim,
    ) -> Result<WorldResponse, WorldError> {
        let mut state = claim.0.try_lock().map_err(|_| WorldError::QueueFull)?;
        if !matches!(*state, ClaimState::Pending) {
            return Err(WorldError::CommandCancelled);
        }
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if key != expected_zone {
            return Err(WorldError::TargetNotInZone);
        }
        let item_id = expected.id as i16;
        if self
            .map_item_claims
            .iter()
            .any(|pending| pending.zone == key && pending.item.id == expected.id)
        {
            return Err(WorldError::MapItemNotFound(item_id));
        }
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        if zone
            .players
            .get(&player_id)
            .is_none_or(|player| player.combat.hp <= 0)
        {
            return Err(WorldError::PlayerDead(player_id));
        }
        let item = super::map_item_for_player(zone, player_id, item_id)?.clone();
        if &item != expected {
            return Err(WorldError::MapItemNotFound(item_id));
        }
        let removed = !super::map_item_remains_after_pick(key.map_id, item.template_id);
        if removed {
            zone.items.retain(|candidate| candidate.id != item.id);
            zone.reserved_item_ids.insert(item.id);
        }
        *state = ClaimState::Claimed(item.clone());
        drop(state);
        self.map_item_claims.push(PendingMapItemClaim {
            claim,
            player_id,
            zone: key,
            item: item.clone(),
            removed,
        });
        Ok(WorldResponse {
            updates: Vec::new(),
            location: Some(key),
            map_items: vec![item],
        })
    }

    pub(crate) fn resolve_map_item_claims(&mut self) -> Vec<WorldUpdate> {
        let mut updates = Vec::new();
        self.map_item_claims.retain(|pending| {
            let mut state = match pending.claim.0.try_lock() {
                Ok(state) => state,
                Err(TryLockError::Poisoned(error)) => error.into_inner(),
                Err(TryLockError::WouldBlock) => return true,
            };
            let delivered = matches!(*state, ClaimState::Delivered);
            let cancelled =
                matches!(*state, ClaimState::Cancelled) || Arc::strong_count(&pending.claim.0) == 1;
            if !delivered && !cancelled {
                return true;
            }
            let Some(zone) = self.zones.get_mut(&pending.zone) else {
                return true;
            };
            zone.reserved_item_ids.remove(&pending.item.id);
            let event = if delivered {
                WorldEvent::MapItemPicked {
                    player_id: pending.player_id,
                    zone: pending.zone,
                    item: pending.item.clone(),
                }
            } else if pending.removed {
                zone.items.insert(0, pending.item.clone());
                *state = ClaimState::Cancelled;
                WorldEvent::MapItemDropped {
                    zone: pending.zone,
                    item: pending.item.clone(),
                }
            } else {
                return false;
            };
            let recipients = if pending.item.template_id.0 == 726 {
                pending.item.owner.into_iter().collect()
            } else {
                zone.recipients()
            };
            updates.push(WorldUpdate { recipients, event });
            false
        });
        updates
    }
}
