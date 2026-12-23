use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(6),
        context_id: 0,
        title: "Tàu vũ trụ Doctor Drief sẵn sàng!".to_owned(),
        options: vec![
            MenuOption {
                label: "Đến Namek".to_owned(),
                action: MenuAction::ChangeMap(MapId(25)),
            },
            MenuOption {
                label: "Đến Saiyan".to_owned(),
                action: MenuAction::ChangeMap(MapId(26)),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
