use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(58),
        context_id: 0,
        title: "Bulma Tương Lai!".to_owned(),
        options: vec![
            MenuOption {
                label: "Đến Quá Khứ".to_owned(),
                action: MenuAction::Custom("travel".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
