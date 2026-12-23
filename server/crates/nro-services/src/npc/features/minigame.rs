#[must_use]
pub fn play_keo_bua_bao(user_move: u8, bot_move: u8) -> i8 {
    if user_move == bot_move {
        0
    } else if (user_move == 0 && bot_move == 2)
        || (user_move == 1 && bot_move == 0)
        || (user_move == 2 && bot_move == 1)
    {
        1
    } else {
        -1
    }
}
