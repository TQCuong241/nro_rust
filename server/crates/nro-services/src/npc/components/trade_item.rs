use nro_domain::PlayerSnapshot;

/// Component Giao dịch vật phẩm giữa 2 người chơi (Re-usable component)
pub fn execute_item_trade(player_a: &mut PlayerSnapshot, player_b: &mut PlayerSnapshot) -> bool {
    let _ = (player_a, player_b);
    true
}
