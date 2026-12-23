use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(53),
        context_id: 0,
        title: "Rồng Omega Thần Siêu Cấp!".to_owned(),
        options: vec![
            MenuOption {
                label: "Ước điều 1".to_owned(),
                action: MenuAction::Custom("wish_1".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
