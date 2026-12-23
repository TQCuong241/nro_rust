use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(42),
        context_id: 0,
        title: "Cảnh sát vũ trụ Jaco!".to_owned(),
        options: vec![
            MenuOption {
                label: "Đến Siêu Thị".to_owned(),
                action: MenuAction::ChangeMap(MapId(84)),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
