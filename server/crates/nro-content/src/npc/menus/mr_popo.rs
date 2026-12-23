use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(61),
        context_id: 0,
        title: "Mr. PoPo Điện Thượng Đế!".to_owned(),
        options: vec![
            MenuOption {
                label: "Điện Thượng Đế".to_owned(),
                action: MenuAction::Custom("god_palace".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
