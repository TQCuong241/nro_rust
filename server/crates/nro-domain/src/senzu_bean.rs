use crate::ItemTemplateId;

pub const SENZU_BEAN_11_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1803);
pub const SENZU_BEAN_11_ICON_ID: i16 = 14_259;
pub const SENZU_BEAN_11_TREE_ICON_ID: i16 = 31_724;
pub const SENZU_BEAN_11_RECOVERY: i64 = 1_000_000;
pub const SENZU_BEAN_11_BUFF_PERCENT: i64 = 15;
pub const SENZU_BEAN_11_BUFF_DURATION_MS: u64 = 3 * 60 * 1_000;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ItemTimeState, LegacyItemTimeEffect};

    #[test]
    fn senzu_bean_11_timer_accepts_old_saves_and_round_trips_without_resetting() {
        let mut state = ItemTimeState::from_legacy(&[0; 34], 1_000).unwrap();
        let effect = LegacyItemTimeEffect::SenzuBean11;
        assert!(!state.legacy_effect_active(effect, 1_000));
        state.activate_legacy_effect(effect, SENZU_BEAN_11_BUFF_DURATION_MS, 1_000);
        let values = state.legacy_values_at(61_000);
        assert_eq!(values.len(), 35);
        assert_eq!(values[34], 120_000);
        let restored = ItemTimeState::from_persisted(&values, 61_000, 0, 0).unwrap();
        assert_eq!(restored.legacy_effect_remaining_ms(effect, 121_000), 60_000);
        assert!(!restored.legacy_effect_active(effect, 181_000));
    }
}
