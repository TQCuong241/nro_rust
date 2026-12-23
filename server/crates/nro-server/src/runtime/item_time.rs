use super::{
    LegacyItemTimeEffect, RuntimeHandler, ScheduledMessageBatch, ScheduledMessageKind,
    ScheduledRuntimeState, TimedItemStateKey,
};
use std::time::Instant;

fn legacy_item_update_order(effect: LegacyItemTimeEffect) -> u8 {
    match effect {
        LegacyItemTimeEffect::BanhTet => 0,
        LegacyItemTimeEffect::BanhChung => 1,
        LegacyItemTimeEffect::ApricotPreserve => 2,
        LegacyItemTimeEffect::PeachPreserve => 3,
        LegacyItemTimeEffect::Mask => 4,
        LegacyItemTimeEffect::DiscipleDouble => 5,
        LegacyItemTimeEffect::Meal => 6,
        LegacyItemTimeEffect::Meal2 => 7,
        LegacyItemTimeEffect::Meal3 => 8,
        LegacyItemTimeEffect::Blood => 9,
        LegacyItemTimeEffect::Energy => 10,
        LegacyItemTimeEffect::CellArmor => 11,
        LegacyItemTimeEffect::Rage => 12,
        LegacyItemTimeEffect::Anonymous => 13,
        LegacyItemTimeEffect::SuperBlood => 14,
        LegacyItemTimeEffect::SuperEnergy => 15,
        LegacyItemTimeEffect::SuperCellArmor => 16,
        LegacyItemTimeEffect::SuperRage => 17,
        LegacyItemTimeEffect::SuperAnonymous => 18,
        LegacyItemTimeEffect::Commeson => 19,
        LegacyItemTimeEffect::DemonTail => 20,
        LegacyItemTimeEffect::MabuBattleProtection => 21,
        LegacyItemTimeEffect::PowerUnlock => 22,
        LegacyItemTimeEffect::CapsuleDetector => 23,
        LegacyItemTimeEffect::SecondaryDetector => 24,
        LegacyItemTimeEffect::RiceCooker => 25,
        LegacyItemTimeEffect::Clover => 26,
        LegacyItemTimeEffect::SenzuBean11 => 27,
        LegacyItemTimeEffect::EquipmentDropTicket => 28,
    }
}

pub(super) fn legacy_item_refreshes_points(effect: LegacyItemTimeEffect) -> bool {
    matches!(
        effect,
        LegacyItemTimeEffect::BanhTet
            | LegacyItemTimeEffect::SenzuBean11
            | LegacyItemTimeEffect::BanhChung
            | LegacyItemTimeEffect::ApricotPreserve
            | LegacyItemTimeEffect::PeachPreserve
            | LegacyItemTimeEffect::Mask
            | LegacyItemTimeEffect::DiscipleDouble
            | LegacyItemTimeEffect::Meal
            | LegacyItemTimeEffect::Meal2
            | LegacyItemTimeEffect::Meal3
            | LegacyItemTimeEffect::Blood
            | LegacyItemTimeEffect::Energy
            | LegacyItemTimeEffect::Rage
            | LegacyItemTimeEffect::SuperBlood
            | LegacyItemTimeEffect::SuperEnergy
            | LegacyItemTimeEffect::SuperRage
    )
}

impl RuntimeHandler {
    pub(super) fn complete_due_owner_item_actions(
        &self,
        session_id: u64,
        now: Instant,
    ) -> Vec<ScheduledMessageBatch> {
        let pending = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .take_due_owner_items(session_id, now);
        pending
            .into_iter()
            .map(|pending| ScheduledMessageBatch {
                session: pending.session,
                kind: ScheduledMessageKind::TimedItem,
                messages: self.complete_timed_item_expiry(pending),
            })
            .collect()
    }
}

impl ScheduledRuntimeState {
    fn take_due_owner_items(
        &mut self,
        session_id: u64,
        now: Instant,
    ) -> Vec<super::PendingTimedItemExpiry> {
        let mut keys = self
            .timed_item_expiries
            .iter()
            .filter_map(|(key, pending)| {
                let TimedItemStateKey::Legacy(effect) = pending.state_key else {
                    return None;
                };
                (key.0 == session_id && pending.completes_at <= now)
                    .then_some((*key, legacy_item_update_order(effect)))
            })
            .collect::<Vec<_>>();
        keys.sort_unstable_by_key(|(_, order)| *order);
        keys.into_iter()
            .filter_map(|(key, _)| self.timed_item_expiries.remove(&key))
            .collect()
    }
}
