use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(34),
        context_id: 0,
        title: "Tapion giữ chiếc hộp âm nhạc thần bí!".to_owned(),
        options: vec![
            MenuOption {
                label: "Mở hộp".to_owned(),
                action: MenuAction::Custom("tapion_open".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
