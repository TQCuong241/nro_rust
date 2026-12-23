use nro_domain::PlayerSnapshot;

#[must_use]
pub fn summon_dragon_wish(_player: &PlayerSnapshot, wish_id: u8) -> &'static str {
    match wish_id {
        1 => "Ước thêm 200 triệu vàng thành công!",
        2 => "Ước đệ tử VIP thành công!",
        _ => "Rồng thần đáp ứng nguyện ước!",
    }
}
