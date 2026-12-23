use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(28),
        context_id: 0,
        title: "Ghi danh võ thuật!".to_owned(),
        options: vec![
            MenuOption {
                label: "Ghi danh".to_owned(),
                action: MenuAction::Custom("register".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
