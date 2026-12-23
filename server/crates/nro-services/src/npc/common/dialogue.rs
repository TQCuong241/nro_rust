use crate::npc_packets::encode_npc_menu;
use nro_domain::NpcTemplateId;
use nro_protocol::Message;

pub fn format_dialogue<'a>(
    npc_id: i16,
    text: &str,
    options: impl IntoIterator<Item = &'a str>,
) -> Result<Message, String> {
    encode_npc_menu(NpcTemplateId(npc_id), text, options).map_err(|err| err.to_string())
}
