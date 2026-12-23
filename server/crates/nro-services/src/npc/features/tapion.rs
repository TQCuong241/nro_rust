use nro_domain::PlayerSnapshot;

#[must_use]
pub fn tapion_dialogue(_player: &PlayerSnapshot, selection: usize) -> &'static str {
    match selection {
        0 => "Hành tinh Tapion đang chờ bạn!",
        _ => "Chúc bạn may mắn!",
    }
}
