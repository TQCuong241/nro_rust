use nro_domain::PlayerSnapshot;

/// Gia hạn thời gian sử dụng bùa cho người chơi (Re-usable NPC component)
pub fn extend_charm_duration(player: &mut PlayerSnapshot, charm_id: i16, duration_ms: u64) -> bool {
    super::super::features::charm::add_charm_duration(player, charm_id, duration_ms)
}
