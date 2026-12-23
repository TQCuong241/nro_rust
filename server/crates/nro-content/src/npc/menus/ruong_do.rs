use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(3),
        context_id: 0,
        title: "Rương đồ cá nhân!".to_owned(),
        options: vec![
            MenuOption {
                label: "Mở rương".to_owned(),
                action: MenuAction::Custom("open_box".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
