use nro_domain::PlayerSnapshot;

pub fn add_charm_duration(player: &mut PlayerSnapshot, charm_id: i16, duration_ms: u64) -> bool {
    let _ = (charm_id, duration_ms);
    player.gems > 0
}
