use nro_domain::PlayerSnapshot;

pub fn restore_player_vitals(player: &mut PlayerSnapshot) -> (i64, i64) {
    player.hp = player.max_hp;
    player.mp = player.max_mp;
    (player.hp, player.mp)
}
