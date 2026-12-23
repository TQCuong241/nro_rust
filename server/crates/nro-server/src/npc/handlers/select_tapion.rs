use nro_domain::PlayerSnapshot;
use nro_services::npc::tapion::tapion_dialogue;

#[must_use]
pub fn process_tapion_select(player: &PlayerSnapshot, selection: usize) -> &'static str {
    tapion_dialogue(player, selection)
}
